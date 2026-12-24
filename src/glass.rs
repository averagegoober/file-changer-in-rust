use super::*;
use egui::{Align2, FontId, Frame, Mesh, Rect, Sense, Shape, Stroke, StrokeKind, Ui, pos2, vec2};
const TEXT: Color32 = Color32::from_rgb(15, 43, 62);
const MUTED: Color32 = Color32::from_rgb(57, 82, 103);
const ICE: Color32 = Color32::from_rgb(0, 94, 150);
const RIM: Color32 = Color32::from_rgba_premultiplied(205, 205, 205, 205);
fn tint(r: u8, g: u8, b: u8, a: u8) -> Color32 {
    Color32::from_rgba_unmultiplied(r, g, b, a)
}
fn panel(dark: bool) -> Frame {
    Frame::new()
        .inner_margin(22)
        .corner_radius(28)
        .stroke(Stroke::new(
            1.,
            if dark {
                Color32::from_white_alpha(55)
            } else {
                RIM
            },
        ))
        .fill(if dark {
            tint(8, 19, 34, 156)
        } else {
            Color32::from_white_alpha(135)
        })
        .shadow(egui::epaint::Shadow {
            offset: [0, 8],
            blur: 28,
            spread: 0,
            color: tint(13, 57, 88, 34),
        })
}
// Sample overlapping wave fronts. Bend the samples near the two glass edges.
fn backdrop(ui: &Ui, dark: bool) {
    let r = ui.max_rect();
    let mut mesh = Mesh::default();
    let sheets = [
        Rect::from_min_max(
            r.min + vec2(16., 16.),
            pos2(r.left() + 222., r.bottom() - 16.),
        ),
        Rect::from_min_max(r.min + vec2(238., 16.), r.max - vec2(16., 16.)),
    ];
    let nx = 180;
    let ny = 134;
    for j in 0..=ny {
        for i in 0..=nx {
            let mut u = i as f32 / nx as f32;
            let mut v = j as f32 / ny as f32;
            let p = r.min + vec2(u * r.width(), v * r.height());
            let mut shine = 0.;
            for s in sheets {
                let q = (p - s.center()).abs() - s.size() * 0.5 + vec2(28., 28.);
                let d = q.max(egui::Vec2::ZERO).length() + q.x.max(q.y).min(0.) - 28.;
                if (-22.0..=0.).contains(&d) {
                    let k = (1. + d / 22.).powi(3);
                    shine = k * 0.46;
                    u += k * (u - 0.5) * 0.095;
                    v += k * (v - 0.5) * 0.16;
                }
            }
            let mut col = Color32::from_rgb(212, 235, 245);
            let mut mix = |c: Color32, t: f32| {
                col = col.lerp_to_gamma(c, t.clamp(0., 1.));
            };
            mix(Color32::from_rgb(255, 226, 190), u * 1.4 - v * 1.6);
            for (h, amp, phase, c) in [
                (0.29, 0.17, 0.3, [75, 196, 210]),
                (0.48, 0.21, 1.4, [26, 125, 192]),
                (0.68, 0.24, 2.5, [22, 93, 169]),
                (0.88, 0.21, 3.6, [27, 187, 192]),
            ] {
                let f = v - h - amp * (u * 5. + phase).sin();
                mix(
                    Color32::from_rgb(c[0], c[1], c[2]),
                    (f * 9. + 0.32).clamp(0., 1.) * (1.1 - f).max(0.),
                );
                mix(Color32::WHITE, 0.53 * (-f.abs() * 54.).exp());
            }
            mix(Color32::WHITE, shine);
            if dark {
                let [r, g, b, _] = col.to_array();
                col = Color32::from_rgb(5 + r / 8, 11 + g / 4, 26 + b / 3)
                    .lerp_to_gamma(Color32::from_rgb(91, 183, 225), shine * 0.6);
            }
            mesh.colored_vertex(p, col);
            if i > 0 && j > 0 {
                let k = j * (nx + 1) + i;
                mesh.add_triangle(k - nx - 2, k - nx - 1, k);
                mesh.add_triangle(k - nx - 2, k, k - 1);
            }
        }
    }
    ui.painter().add(mesh);
}
fn folder(ui: &Ui, r: Rect) {
    let p = ui.painter();
    let c = r.center() - vec2(0., 25.);
    let quad = |pts: [(f32, f32); 4], fill: Color32| {
        p.add(Shape::convex_polygon(
            pts.into_iter().map(|(x, y)| c + vec2(x, y)).collect(),
            fill,
            Stroke::new(1., RIM),
        ));
    };
    p.rect_filled(
        Rect::from_center_size(c - vec2(19., 24.), vec2(43., 19.)),
        6.,
        Color32::from_rgb(11, 107, 184),
    );
    p.rect_filled(
        Rect::from_center_size(c, vec2(82., 55.)),
        8.,
        Color32::from_rgb(11, 107, 184),
    );
    quad(
        [(-31., -33.), (10., -43.), (22., 9.), (-20., 19.)],
        Color32::from_rgb(213, 237, 254),
    );
    quad(
        [(-9., -44.), (32., -35.), (22., 15.), (-20., 6.)],
        Color32::WHITE,
    );
    for dy in [0., 6., 12.] {
        p.line_segment(
            [c + vec2(-3., -34. + dy), c + vec2(21., -29. + dy)],
            Stroke::new(2., Color32::from_rgb(149, 197, 230)),
        );
    }
    quad(
        [(-47., -14.), (47., -14.), (39., 28.), (-39., 28.)],
        tint(59, 183, 242, 223),
    );
    p.line_segment(
        [c + vec2(-41., -11.), c + vec2(40., -11.)],
        Stroke::new(1., RIM),
    );
}
fn brand(ui: &mut Ui, text: Color32, muted: Color32) {
    let (r, _) = ui.allocate_exact_size(vec2(ui.available_width(), 60.), Sense::hover());
    let p = ui.painter();
    let a = r.min + vec2(3., 9.);
    p.rect_filled(Rect::from_min_size(a, vec2(33., 36.)), 10., ICE);
    icon(ui, a + vec2(6., 8.), "PDF", Color32::WHITE, 1.);
    p.text(
        a + vec2(43., 7.),
        Align2::LEFT_CENTER,
        "File Changer",
        FontId::proportional(19.),
        text,
    );
    p.text(
        a + vec2(43., 27.),
        Align2::LEFT_CENTER,
        "in Rust",
        FontId::proportional(14.),
        muted,
    );
}

fn icon(ui: &Ui, origin: egui::Pos2, id: &str, c: Color32, scale: f32) {
    let p = ui.painter();
    let pt = |x: f32, y: f32| origin + vec2(x, y) * scale;
    let line = |a: &[(i8, i8)]| {
        p.add(Shape::line(
            a.iter().map(|&(x, y)| pt(x as f32, y as f32)).collect(),
            Stroke::new(1.55 * scale, c),
        ));
    };
    let rect = |x, y, w, h| {
        p.rect_stroke(
            Rect::from_min_size(pt(x, y), vec2(w, h) * scale),
            3.,
            Stroke::new(1.5 * scale, c),
            StrokeKind::Inside,
        );
    };
    match id {
        "Integrity" => {
            line(&[
                (10, 1),
                (18, 4),
                (17, 12),
                (14, 16),
                (10, 19),
                (6, 16),
                (3, 12),
                (2, 4),
                (10, 1),
            ]);
            line(&[(6, 9), (9, 12), (14, 7)])
        }
        "Images" => {
            rect(1., 2., 18., 16.);
            line(&[(2, 15), (7, 10), (10, 13), (14, 9), (18, 13)]);
            p.circle_filled(pt(6., 6.), 1.5 * scale, c);
        }
        "Tables" => {
            rect(1., 2., 18., 16.);
            line(&[(2, 7), (18, 7)]);
            line(&[(2, 12), (18, 12)]);
            line(&[(8, 7), (8, 17)])
        }
        "ZIP" => {
            rect(2., 3., 16., 15.);
            for y in (3..12).step_by(3) {
                line(&[(9, y), (11, y)])
            }
            rect(8., 12., 4., 4.)
        }
        "JSON" => {
            line(&[
                (7, 2),
                (5, 2),
                (4, 4),
                (4, 8),
                (2, 10),
                (4, 12),
                (4, 16),
                (5, 18),
                (7, 18),
            ]);
            line(&[
                (13, 2),
                (15, 2),
                (16, 4),
                (16, 8),
                (18, 10),
                (16, 12),
                (16, 16),
                (15, 18),
                (13, 18),
            ])
        }
        "Rename" => {
            line(&[
                (2, 17),
                (3, 13),
                (14, 2),
                (18, 6),
                (7, 17),
                (2, 18),
                (2, 17),
            ]);
            line(&[(12, 5), (15, 8)]);
            line(&[(12, 17), (18, 17)])
        }
        "Duplicates" => {
            rect(2., 2., 12., 12.);
            rect(7., 7., 12., 12.)
        }
        "Metadata" => {
            p.circle_stroke(pt(10., 10.), 8. * scale, Stroke::new(1.5 * scale, c));
            line(&[(10, 9), (10, 15)]);
            p.circle_filled(pt(10., 6.), scale, c);
        }
        "drop" => {
            line(&[(2, 12), (2, 17), (18, 17), (18, 12)]);
            line(&[(10, 2), (10, 13)]);
            line(&[(5, 7), (10, 2), (15, 7)])
        }
        _ => {
            line(&[(3, 1), (12, 1), (17, 6), (17, 19), (3, 19), (3, 1)]);
            line(&[(12, 1), (12, 6), (17, 6)]);
            line(&[(6, 10), (14, 10)]);
            line(&[(6, 14), (12, 14)])
        }
    }
}

impl App {
    pub fn glass(&mut self, ui: &mut Ui, idle: bool) {
        let dark = self.dark;
        let (ink, muted, accent, rim) = if dark {
            (
                Color32::from_rgb(236, 246, 255),
                Color32::from_rgb(175, 203, 224),
                Color32::from_rgb(135, 223, 255),
                Color32::from_white_alpha(54),
            )
        } else {
            (TEXT, MUTED, ICE, RIM)
        };
        let glass = |a: u8| Color32::from_white_alpha(if dark { a / 5 } else { a });
        backdrop(ui, dark);
        ui.spacing_mut().item_spacing = vec2(9., 10.);
        ui.spacing_mut().button_padding = vec2(14., 9.);
        let v = ui.visuals_mut();
        v.override_text_color = Some(ink);
        v.weak_text_color = Some(muted);
        v.extreme_bg_color = if dark {
            tint(4, 15, 32, 139)
        } else {
            glass(122)
        };
        v.selection.bg_fill = tint(60, 140, 214, 95);
        v.selection.stroke = Stroke::new(1., accent);
        let w = &mut v.widgets;
        for a in [
            &mut w.inactive,
            &mut w.hovered,
            &mut w.active,
            &mut w.open,
            &mut w.noninteractive,
        ] {
            a.corner_radius = 17.into();
            a.bg_stroke = Stroke::new(1., rim);
            a.fg_stroke.color = ink
        }
        w.inactive.weak_bg_fill = glass(115);
        w.hovered.weak_bg_fill = rim;
        w.active.weak_bg_fill = glass(245);
        egui::Panel::left("tools")
            .exact_size(238.)
            .resizable(false)
            .show_separator_line(false)
            .frame(panel(dark).outer_margin(16).inner_margin(14))
            .show(ui, |ui| {
                brand(ui, ink, muted);
                ui.add_enabled_ui(idle, |ui| {
                    ui.spacing_mut().item_spacing.y = 4.;
                    for name in [
                        "Images",
                        "PDF",
                        "Tables",
                        "JSON",
                        "ZIP",
                        "Rename",
                        "Duplicates",
                        "Metadata",
                        "Integrity",
                    ] {
                        if name == "Rename" {
                            ui.add_space(8.);
                            ui.separator();
                            ui.add_space(8.)
                        }
                        let i = TOOLS.iter().position(|t| t.title == name).unwrap();
                        let (r, res) =
                            ui.allocate_exact_size(vec2(ui.available_width(), 42.), Sense::click());
                        let active = i == self.tool;
                        if active || res.hovered() {
                            ui.painter()
                                .rect_filled(r, 21., glass(if active { 181 } else { 90 }));
                            ui.painter().rect_stroke(
                                r,
                                21.,
                                Stroke::new(1., rim),
                                StrokeKind::Inside,
                            );
                        }
                        let color = if active { accent } else { ink };
                        icon(ui, r.left_center() + vec2(14., -9.), name, color, 0.93);
                        ui.painter().text(
                            r.left_center() + vec2(45., 0.),
                            Align2::LEFT_CENTER,
                            match name {
                                "Integrity" => "Checksums",
                                "Tables" => "Tables",
                                _ => name,
                            },
                            FontId::proportional(16.),
                            color,
                        );
                        if res
                            .on_hover_cursor(egui::CursorIcon::PointingHand)
                            .clicked()
                            && !active
                        {
                            self.tool = i;
                            self.action = 0;
                            self.arg.clear();
                            self.confirm = false;
                            self.log.clear()
                        }
                    }
                    ui.add_space((ui.available_height() - 125.).max(5.));
                    if ui.checkbox(&mut self.dark, "Dark mode").changed() {
                        ui.ctx().set_theme(if self.dark {
                            egui::Theme::Dark
                        } else {
                            egui::Theme::Light
                        });
                        ui.ctx().request_repaint();
                    }
                    ui.collapsing("Settings", |ui| {
                        ui.label("Worker threads");
                        ui.spacing_mut().slider_width = 88.;
                        ui.add(egui::Slider::new(&mut self.workers, 1..=8));
                    });
                });
            });
        egui::CentralPanel::default()
            .frame(
                panel(dark)
                    .outer_margin(egui::Margin {
                        left: 0,
                        right: 16,
                        top: 16,
                        bottom: 16,
                    })
                    .inner_margin(28),
            )
            .show(ui, |ui| {
                let t = &TOOLS[self.tool];
                let heading = match t.title {
                    "Images" => "Convert images",
                    "PDF" => "Edit PDF pages",
                    "Tables" => "Convert tables",
                    "JSON" => "Format JSON",
                    "ZIP" => "ZIP archives",
                    "Rename" => "Rename files",
                    "Duplicates" => "Find duplicates",
                    "Metadata" => "Remove metadata",
                    _ => "Checksums",
                };
                ui.horizontal(|ui| {
                    ui.label(RichText::new(heading).strong().size(28.));
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        #[cfg(windows)]
                        if ui
                            .add_enabled(idle, egui::Button::new("+  Add files"))
                            .clicked()
                        {
                            self.add(pick())
                        }
                        if !self.files.is_empty()
                            && ui.add_enabled(idle, egui::Button::new("Clear")).clicked()
                        {
                            self.files.clear();
                            self.confirm = false
                        }
                    });
                });
                ui.add_space(4.);
                ui.add_enabled_ui(idle, |ui| {
                    let h = if self.log.is_empty() {
                        (ui.available_height() - 315.).clamp(172., 340.)
                    } else {
                        146.
                    };
                    let active = ui.input(|i| !i.raw.hovered_files.is_empty());
                    Frame::new()
                        .corner_radius(22)
                        .stroke(Stroke::new(1., if active { accent } else { rim }))
                        .fill(glass(if active { 190 } else { 95 }))
                        .inner_margin(10)
                        .show(ui, |ui| {
                            ui.set_width(ui.available_width());
                            ui.set_min_height(h);
                            if self.files.is_empty() {
                                let (r, res) = ui.allocate_exact_size(
                                    vec2(ui.available_width(), h),
                                    Sense::click(),
                                );
                                folder(ui, r);
                                ui.painter().text(
                                    r.center() + vec2(0., 35.),
                                    Align2::CENTER_CENTER,
                                    if t.title == "Images" {
                                        "Drop images here"
                                    } else {
                                        "Drop files here"
                                    },
                                    FontId::proportional(20.),
                                    ink,
                                );
                                ui.painter().text(
                                    r.center() + vec2(0., 61.),
                                    Align2::CENTER_CENTER,
                                    if t.title == "Images" {
                                        "PNG, JPEG, WebP, BMP or TIFF"
                                    } else {
                                        "Select one or more local files"
                                    },
                                    FontId::proportional(14.),
                                    muted,
                                );
                                #[cfg(windows)]
                                if res
                                    .on_hover_cursor(egui::CursorIcon::PointingHand)
                                    .clicked()
                                {
                                    self.add(pick())
                                }
                            } else {
                                let mut remove = None;
                                egui::ScrollArea::vertical()
                                    .id_salt("files")
                                    .max_height(h)
                                    .show_rows(ui, 32., self.files.len(), |ui, range| {
                                        for i in range {
                                            let path = &self.files[i];
                                            ui.horizontal(|ui| {
                                                if ui
                                                    .small_button("×")
                                                    .on_hover_text("Remove from list")
                                                    .clicked()
                                                {
                                                    remove = Some(i)
                                                }
                                                ui.add(
                                                    egui::Label::new(
                                                        path.file_name()
                                                            .unwrap_or_default()
                                                            .to_string_lossy(),
                                                    )
                                                    .truncate(),
                                                )
                                                .on_hover_text(path.display().to_string());
                                            });
                                        }
                                    });
                                if let Some(i) = remove {
                                    self.files.remove(i);
                                    self.confirm = false
                                }
                            }
                        });
                    ui.collapsing("Add by path", |ui| {
                        ui.horizontal(|ui| {
                            let edit = ui.add(
                                egui::TextEdit::singleline(&mut self.path)
                                    .desired_width(ui.available_width() - 90.)
                                    .margin(9)
                                    .hint_text("Local file path"),
                            );
                            let enter =
                                edit.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
                            if (ui.button("Add").clicked() || enter) && !self.path.is_empty() {
                                self.add(vec![PathBuf::from(self.path.trim().trim_matches('"'))]);
                                self.path.clear()
                            }
                        });
                    });
                    ui.add_space(3.);
                    ui.horizontal_wrapped(|ui| {
                        if t.title == "Images" {
                            ui.label(RichText::new("Convert to").size(15.));
                            ui.add_space(8.)
                        }
                        if t.actions.len() > 1 {
                            for (i, a) in t.actions.iter().enumerate() {
                                let selected = self.action == i;
                                let b = egui::Button::new(
                                    RichText::new(*a).size(14.).color(if selected {
                                        accent
                                    } else {
                                        ink
                                    }),
                                )
                                .fill(glass(if selected { 228 } else { 60 }))
                                .stroke(Stroke::new(
                                    1.,
                                    if selected { Color32::WHITE } else { glass(98) },
                                ));
                                if ui.add(b).clicked() && !selected {
                                    self.action = i;
                                    self.confirm = false;
                                    if t.title != "Rename" {
                                        self.arg.clear()
                                    }
                                }
                            }
                        }
                    });
                    let action = t.actions[self.action];
                    if t.title == "Images" {
                        ui.horizontal(|ui| {
                            ui.label(RichText::new("Fit within").size(15.));
                            ui.add_space(15.);
                            ui.add(
                                egui::TextEdit::singleline(&mut self.arg)
                                    .desired_width(159.)
                                    .margin(10)
                                    .hint_text("Original size"),
                            );
                            ui.label(RichText::new("e.g. 1600x900").color(muted));
                        });
                    } else {
                        let tip = if t.title == "Integrity" && action.starts_with("Create") {
                            "Saves a checksum beside each file."
                        } else {
                            t.hint
                        };
                        ui.label(RichText::new(tip).size(14.));
                        let hint = match action {
                            "Verify SHA-256" | "Verify BLAKE3" => {
                                Some("Expected digest or leave blank")
                            }
                            "Reorder" | "Extract pages" => Some("Page numbers, e.g. 3,1-2"),
                            "Rotate" => Some("Degrees clockwise"),
                            "Preview" | "Apply rename" if t.title == "Rename" => {
                                Some("{name}-{n}.{ext}")
                            }
                            _ => None,
                        };
                        if let Some(hint) = hint
                            && ui
                                .add(
                                    egui::TextEdit::singleline(&mut self.arg)
                                        .margin(9)
                                        .desired_width(f32::INFINITY)
                                        .hint_text(hint),
                                )
                                .changed()
                        {
                            self.confirm = false
                        }
                    }
                });
                let a = t.actions[self.action];
                let sensitive = matches!(a, "Recycle copies" | "Apply rename" | "Undo rename");
                if sensitive && idle {
                    ui.checkbox(
                        &mut self.confirm,
                        "I reviewed the preview and confirm changes to originals",
                    );
                }
                if !self.log.is_empty() {
                    ui.separator();
                    egui::ScrollArea::vertical()
                        .id_salt("log")
                        .max_height((ui.available_height() - 70.).max(48.))
                        .show(ui, |ui| {
                            for l in &self.log {
                                ui.colored_label(
                                    if l.starts_with("Error") {
                                        if dark {
                                            Color32::LIGHT_RED
                                        } else {
                                            Color32::from_rgb(133, 22, 25)
                                        }
                                    } else {
                                        ink
                                    },
                                    l,
                                );
                            }
                        });
                }
                ui.add_space((ui.available_height() - 45.).max(0.));
                ui.scope(|ui| {
                    ui.horizontal(|ui| {
                        let msg = if !idle {
                            "Working…".to_string()
                        } else if self.files.is_empty() {
                            "No files selected".into()
                        } else {
                            format!("{} selected", self.files.len())
                        };
                        ui.label(RichText::new(msg).size(14.));
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            if idle {
                                let ready = (!self.files.is_empty()
                                    || matches!(a, "Preview undo" | "Undo rename"))
                                    && (!sensitive || self.confirm);
                                let title = if t.title == "Images" {
                                    format!("Convert to {a}")
                                } else {
                                    a.to_string()
                                };
                                let button = egui::Button::new(
                                    RichText::new(title).size(16.).color(Color32::WHITE),
                                )
                                .fill(if dark {
                                    Color32::from_rgb(0, 107, 166)
                                } else {
                                    accent
                                })
                                .min_size(vec2(174., 44.))
                                .corner_radius(22);
                                if ui.add_enabled(ready, button).clicked() {
                                    self.start(ui.ctx())
                                }
                            } else if ui.button("Cancel").clicked() {
                                self.stop.store(true, Ordering::Relaxed)
                            }
                        });
                    });
                });
            });
    }
}

pub fn window_icon() -> egui::IconData {
    let mut rgba = Vec::with_capacity(64 * 64 * 4);
    for y in 0i32..64 {
        for x in 0i32..64 {
            let mut c = [0, 0, 0, 0];
            for (cy, color) in [
                (45, [118, 133, 255, 255]),
                (32, [70, 188, 228, 255]),
                (19, [120, 235, 225, 255]),
            ] {
                if (x - 32).abs() * 2 + (y - cy).abs() * 5 <= 60 {
                    c = color;
                }
            }
            rgba.extend(c);
        }
    }
    egui::IconData {
        rgba,
        width: 64,
        height: 64,
    }
}
