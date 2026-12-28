//! The window on a phone: the 3D view fills the screen, tools sit at the bottom within reach of a
//! thumb, and steps, properties and parts slide up over part of the view. Only in the browser.

use super::*;

/// What the sheet over the view shows.
#[derive(Clone, Copy, PartialEq)]
pub(super) enum Sheet { None, Steps, Props }

const BAR: Color32 = Color32::from_rgb(33, 36, 43);

/// Room for fingers in the phone layout, and back to the usual sizes when it goes.
fn sizes(ctx: &egui::Context, phone: bool) {
    ctx.all_styles_mut(|s| {
        let d = egui::Style::default();
        s.spacing.interact_size.y = if phone { 36.0 } else { d.spacing.interact_size.y };
        s.spacing.button_padding = if phone { Vec2::new(12.0, 7.0) } else { Vec2::new(8.0, 3.0) };
        s.spacing.item_spacing = if phone { Vec2::new(8.0, 8.0) } else { Vec2::new(6.0, 5.0) };
        s.spacing.icon_width = if phone { 22.0 } else { d.spacing.icon_width };
        for (k, f) in &mut s.text_styles {
            if matches!(k, egui::TextStyle::Body | egui::TextStyle::Button) { f.size = d.text_styles[k].size + if phone { 1.5 } else { 0.0 }; }
        }
    });
}

impl App {
    /// Pick the layout for the size of the page. True on a phone.
    pub(super) fn phone_check(&mut self, ctx: &egui::Context) -> bool {
        let r = ctx.content_rect();
        let phone = r.width() < 640.0 || r.height() < 480.0;
        if phone != self.phone { self.phone = phone; sizes(ctx, phone); TYPED_ONLY.store(phone, std::sync::atomic::Ordering::Relaxed); }
        // A finger covers more than a mouse pointer does.
        self.reach = if ctx.input(|i| i.has_touch_screen()) { 2.0 } else { 1.0 };
        // Sizes get the number keyboard. Properties take negative numbers and sums too, which it cannot type.
        let num = self.live.is_some();
        if num != self.num_keys { self.num_keys = num; crate::web::number_keys(num); }
        phone
    }

    pub(super) fn phone_ui(&mut self, ui: &mut egui::Ui) {
        // A new step without a value on the view opens its properties; done with it, they close.
        if self.selected != self.sheet_sel {
            self.sheet_sel = self.selected;
            self.sheet = match (self.selected, self.live.is_some()) { (Some(_), false) => Sheet::Props, _ => Sheet::None };
        }
        if self.fit_built && self.build.is_none() { self.fit_built = false; self.fit(); }
        // A tool needs the view.
        if self.tool != self.sheet_tool { self.sheet_tool = self.tool; if self.tool != Tool::Select { self.sheet = Sheet::None; } }
        if self.live.is_some() || self.play.is_some() { self.sheet = Sheet::None; }
        let area = ui.ctx().content_rect();
        let wide = area.width() > area.height();
        // With the keyboard up there is no room for tools, and nobody is reaching for them.
        // Touching a button ends the typing, but the button must stay put until the finger lifts.
        if !ui.input(|i| i.pointer.any_down() || i.pointer.any_released()) { self.typing = self.box_keys; }
        let typing = self.typing;
        let bar = |x, y| egui::Frame::new().fill(BAR).inner_margin(egui::Margin::symmetric(x, y));
        egui::Panel::top("phone_top").frame(bar(8, 4)).show(ui, |ui| self.phone_top(ui, wide));
        if !typing { egui::Panel::bottom("phone_tools").frame(bar(6, 4)).show(ui, |ui| self.phone_tools(ui, wide)); }
        if self.sheet != Sheet::None {
            let p = if wide { egui::Panel::right("phone_side").exact_size((area.width() * 0.42).min(340.0)) } else { egui::Panel::bottom("phone_sheet").exact_size(area.height() * 0.42) };
            // A name of its own: the panels around it come and go, and a box being typed in must stay the same box.
            p.resizable(false).show(ui, |ui| ui.scope_builder(egui::UiBuilder::new().scope_id(egui::Id::NULL.with("phone_sheet_in")), |ui| {
                // The sheet scrolls wherever the finger went down in it, on a number too.
                let (sheet, layer) = (ui.max_rect(), ui.layer_id());
                let own = egui::scroll_area::ScrollSource { drag: egui::scroll_area::DragScroll::Never, ..Default::default() };
                egui::ScrollArea::vertical().id_salt("phone_sheet").auto_shrink(false).scroll_source(own).show(ui, |ui| {
                    match (self.sheet, self.tab) {
                        (_, Tab::Assembly) => self.asm_panel(ui),
                        (Sheet::Steps, _) => { self.phone_material(ui); self.browser(ui) }
                        _ if self.sketching() => self.sketch_panel(ui),
                        _ => self.props(ui),
                    }
                    // The keyboard takes half the screen: keep the box being typed in above it.
                    if typing && !ui.input(|i| i.pointer.any_down()) {
                        let ctx = ui.ctx().clone();
                        if let Some(r) = ctx.memory(|m| m.focused()).and_then(|id| ctx.read_response(id)) { ui.scroll_to_rect(r.rect.expand(6.0), None); }
                    }
                    // Last, or a list inside the sheet would take it.
                    let (from, d) = ui.input(|i| (i.pointer.press_origin(), i.pointer.delta()));
                    if from.is_some_and(|p| sheet.contains(p) && ui.ctx().layer_id_at(p) == Some(layer)) && ui.input(|i| i.pointer.is_decidedly_dragging()) { ui.scroll_with_delta(Vec2::new(0.0, d.y)); }
                });
            }));
        }
        if !self.error.is_empty() || !wide && !typing { egui::Panel::bottom("phone_info").frame(bar(8, 3)).show(ui, |ui| self.phone_info(ui, wide || typing)); }
        egui::CentralPanel::default().frame(egui::Frame::NONE).show(ui, |ui| self.viewport(ui));
    }

    fn phone_top(&mut self, ui: &mut egui::Ui, wide: bool) {
        ui.horizontal(|ui| {
            self.file_menu(ui);
            for (t, c) in [("⟲", Command::Undo), ("⟳", Command::Redo)] {
                if ui.add(egui::Button::new(RichText::new(t).size(19.0)).min_size(Vec2::splat(38.0)).frame(false)).clicked() {
                    // Inside a sketch these step through the sketch, as Ctrl+Z does.
                    if self.sketching() { self.sk_step(matches!(c, Command::Undo)); } else { self.exec(c); }
                }
            }
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                ui.menu_button("View", |ui| {
                    let ctx = ui.ctx().clone();
                    for (n, a) in [("Fit all", "Fit view"), ("Iso", "View iso"), ("Top", "View top"), ("Front", "View front"), ("Right", "View right")] {
                        if ui.button(n).clicked() { self.act(a, &ctx); ui.close(); }
                    }
                    if ui.selectable_label(self.cam.ortho, "True scale").clicked() { self.act("Orthographic / perspective", &ctx); ui.close(); }
                    ui.checkbox(&mut self.beginner, "Hints");
                });
                if ui.add(egui::Button::new(RichText::new("🔍").size(16.0)).min_size(Vec2::splat(38.0))).clicked() { self.palette = Some((String::new(), 0)); }
                // Held sideways there is width to spare and no height: the tabs go up here.
                if wide { self.sheet_buttons(ui); }
                ui.with_layout(egui::Layout::left_to_right(egui::Align::Center), |ui| {
                    if wide { self.phone_tabs(ui, 66.0); }
                    let t = self.design_name();
                    ui.add(egui::Label::new(RichText::new(t).color(Color32::from_gray(200))).truncate());
                });
            });
        });
    }

    fn phone_material(&mut self, ui: &mut egui::Ui) {
        ui.horizontal(|ui| {
            if self.doc.assembly() { self.part_box(ui); }
            self.material_box(ui);
        });
    }

    /// The tools of the open tab in a row that slides sideways, and the tabs.
    fn phone_tools(&mut self, ui: &mut egui::Ui, wide: bool) {
        egui::ScrollArea::horizontal().id_salt(("phone_ribbon", self.rib as u8)).scroll_bar_visibility(egui::scroll_area::ScrollBarVisibility::AlwaysHidden).show(ui, |ui| {
            ui.set_height(76.0);
            self.ribbon(ui);
        });
        if !wide { let w = ui.available_width() / 5.0; self.phone_tabs(ui, w); }
    }

    fn phone_tabs(&mut self, ui: &mut egui::Ui, w: f32) {
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 0.0;
            ui.spacing_mut().button_padding.x = 0.0;
            for (r, n) in [(Rib::Sketch, "Sketch"), (Rib::Solid, "Solid"), (Rib::Modify, "Modify"), (Rib::Inspect, "Inspect"), (Rib::Assemble, "Assemble")] {
                let on = self.rib == r;
                let t = RichText::new(n).size(13.0).strong().color(if on { Color32::WHITE } else { Color32::from_gray(165) });
                let resp = ui.add_sized([w, 38.0], egui::Button::new(t).frame(false));
                if on { let rc = resp.rect; ui.painter().line_segment([rc.left_top() + Vec2::new(8.0, 0.0), rc.right_top() - Vec2::new(8.0, 0.0)], Stroke::new(2.5, ACCENT)); }
                if resp.clicked() { self.set_rib(r); }
            }
        });
    }

    /// The buttons that open the sheet, and what Cuba is doing or what went wrong.
    fn phone_info(&mut self, ui: &mut egui::Ui, only_error: bool) {
        if !self.error.is_empty() {
            ui.horizontal(|ui| {
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    let shut = ui.add(egui::Button::new("✖").min_size(Vec2::splat(36.0))).clicked();
                    ui.with_layout(egui::Layout::left_to_right(egui::Align::Center), |ui| { ui.add(egui::Label::new(RichText::new(&self.error).color(Color32::from_rgb(240, 110, 90))).wrap()); });
                    if shut { self.error.clear(); }
                });
            });
        }
        if only_error { return; }
        // Why a step failed, in full: there is no pointer to hover with.
        if let (Some((i, e)), true) = (&self.doc.fail, self.build.is_none() && self.error.is_empty()) {
            let e: String = e.chars().take(220).collect();
            ui.add(egui::Label::new(RichText::new(format!("Step {} failed: {e}", i + 1)).size(13.0).color(Color32::from_rgb(240, 110, 90))).wrap());
        }
        ui.horizontal(|ui| {
            self.sheet_buttons(ui);
            let t = match &self.build {
                Some((_, t)) if t.elapsed().as_millis() > 150 => { ui.spinner(); format!("Building… {:.1} s", t.elapsed().as_secs_f32()) }
                _ => self.doc.status.clone(),
            };
            ui.add(egui::Label::new(RichText::new(t).size(12.0).color(Color32::from_gray(160))).truncate());
        });
    }

    fn sheet_buttons(&mut self, ui: &mut egui::Ui) {
            let tabs: &[(Sheet, &str)] = if self.tab == Tab::Assembly { &[(Sheet::Steps, "Parts")] } else if self.sketching() { &[(Sheet::Steps, "Steps"), (Sheet::Props, "Constraints")] } else { &[(Sheet::Steps, "Steps"), (Sheet::Props, "Properties")] };
            for (s, n) in tabs {
                let on = self.sheet == *s;
                if ui.add(egui::Button::new(*n).selected(on)).clicked() {
                    if self.live.is_some() { self.live_end(true); self.sheet_sel = self.selected; }
                    self.sheet = if on { Sheet::None } else { *s };
                }
            }
    }

    /// What the keyboard does on a PC (Enter, Esc, Backspace, E) as buttons at the foot of the view.
    pub(super) fn phone_actions(&mut self, ctx: &egui::Context, rect: Rect) {
        if self.live.is_some() || self.ask.is_some() || self.recover.is_some() { return; }
        let (green, grey) = (Color32::from_rgb(46, 140, 80), Color32::from_rgb(70, 75, 87));
        let mut b: Vec<(&str, Color32)> = Vec::new();
        let drawing = !self.poly_pts.is_empty();
        if drawing { b.push(("Undo point", grey)); if self.poly_pts.len() > 1 { b.push(("End line", green)); } }
        else if self.sketching() {
            if !self.sel.is_empty() { b.push(("Delete", grey)); if self.sheet != Sheet::Props { b.push(("Constrain", green)); } }
            else if self.sk_shapes.is_empty() { b.push(("Cancel", grey)); }
            else { b.push(("Finish", green)); b.push(("Extrude", ACCENT)); }
        } else {
            match self.tool {
                Tool::PickEdges(_) | Tool::PickFaces => { b.push(("Cancel", grey)); b.push(("Apply", green)); }
                Tool::Select => {}
                _ => b.push(("Done", green)),
            }
        }
        if b.is_empty() { return; }
        let mut hit = None;
        egui::Area::new(egui::Id::NULL.with("phone_actions")).pivot(egui::Align2::CENTER_BOTTOM).fixed_pos(Pos2::new(rect.center().x, rect.max.y - 10.0)).order(egui::Order::Middle).show(ctx, |ui| {
            ui.horizontal(|ui| for (n, c) in b {
                let t = if n == "Apply" { format!("Apply ({})", self.picked.len()) } else { n.to_string() };
                if ui.add(egui::Button::new(RichText::new(t).size(15.0).strong().color(Color32::WHITE)).fill(c).min_size(Vec2::new(92.0, 44.0)).corner_radius(8.0)).clicked() { hit = Some(n); }
            });
        });
        match hit {
            Some("Undo point") => { self.poly_pts.pop(); self.poly_bulge.truncate(self.poly_pts.len().saturating_sub(1)); }
            Some("End line") => self.take_poly(false),
            Some("Delete") => {
                let mut v: Vec<usize> = self.sel.iter().filter_map(Ent::shape).collect();
                v.sort(); v.dedup();
                if v.is_empty() { self.sel.clear(); } else { self.delete_shapes(&v); }
            }
            Some("Constrain") => self.sheet = Sheet::Props,
            Some("Finish") => { self.finish_sketch(); self.set_rib(Rib::Solid); }
            Some("Extrude") => {
                self.extrude();
                // Straight down on the sketch the height would not show: turn to an angled view.
                if self.live.is_some() { self.act("View iso", ctx); self.fit_built = true; }
            }
            Some("Apply") => self.apply_picks(),
            Some("Cancel" | "Done") => { if self.sketching() { self.finish_sketch(); } self.tool = Tool::Select; self.mate_a = None; self.picked.clear(); }
            _ => {}
        }
    }

    /// The tips for the tool in hand, in terms of fingers.
    pub(super) fn phone_hint(&self) -> &'static str {
        match self.tool {
            Tool::Select => "Tap a face, edge or corner to select it · Drag: turn · Two fingers: zoom and move",
            Tool::Rect | Tool::Circle | Tool::Polygon | Tool::Slot => "Drag to draw (snaps to 1 mm). Two fingers: zoom and move.",
            Tool::Line => "Tap points. Tap the first one to close the shape.",
            Tool::Spline => "Tap points for a smooth curve. Tap the first one to close it.",
            Tool::Trim => "Tap a piece between crossings to remove it.",
            Tool::SkSelect => "Tap points, lines or circles, then Constrain. Drag points to move them.",
            Tool::PickEdges(_) => "Tap edges, then Apply (none = all edges). Drag to turn.",
            Tool::PickFaces => "Tap faces, then Apply. Drag to turn.",
            Tool::SketchFace => "Tap a flat face to sketch on it.",
            Tool::Hole => "Tap a face to drill a hole there.",
            Tool::Mate(_) if self.mate_a.is_some() => "Now tap the matching face on another part.",
            Tool::Mate(2) => "Tap a round face (pin, shaft or hole) on one part.",
            Tool::Mate(_) => "Tap a flat face on one part.",
            Tool::Measure => "Tap two points on the part to measure between them.",
            Tool::Move => "Drag a part to move it. Drag empty space to turn.",
        }
    }
}
