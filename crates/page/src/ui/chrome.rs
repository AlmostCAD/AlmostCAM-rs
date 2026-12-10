//! The classic's window chrome (its `WIN.DLG` mechanism) for the floating windows: a window
//! moves by its title bar, is sized by any edge or corner (egui's own handles), is maximised
//! and restored by a double click on the title bar or the maximise button, and is minimised to
//! the tray (bottom left) where a chip restores it. A window that closes leaves the tray; one an
//! opener asks for again comes out of it (`show_again`). A modal window (all but the first-cut
//! checklist and the piece label card) keeps Tab to itself.
//!
//! Differences, on purpose: the two buttons sit in the first row of the window's content (egui's
//! title bar has no room for more than its own close button), at its left because a right-aligned
//! row would make a window that sizes itself as wide as the screen.

use egui::{Align2, Context, Id, InnerResponse, Pos2, Rect, Response, Sense, Shape, Stroke, Ui, Vec2, WidgetInfo, Window, Role};

/// The page's floating window: `egui::Window` with the classic's chrome added.
pub struct Win<'a> {
    title: String,
    inner: Window<'a>,
    /// A modal window holds the keyboard and the pointer: Tab stays inside the top one (the classic's `modal` windows; the checklist and the piece label
    /// card are not).
    modal: bool,
}

#[derive(Clone, Default)]
struct St {
    min: bool,
    max: bool,
    /// The frame that last changed `min` or `max`: egui may run a frame's code twice with the same
    /// input (a sizing pass), and a click must not toggle twice for that.
    frame: u64,
}

/// The windows drawn this frame and last (a window that stops being drawn has closed).
#[derive(Clone, Default)]
struct Seen {
    now: Vec<String>,
    known: Vec<String>,
}

fn state_id(title: &str) -> Id {
    Id::unique(("jd-win", title))
}

/// The id of a window while it is maximised: its own Area and size, so that the window as it was
/// (where it sat, how big it was) is still there when the size is restored.
fn max_id(title: &str) -> Id {
    Id::unique(("jd-win-max", title))
}

/// Whether `layer` is the one the window titled `title` is drawn in (where it sits, or maximised).
pub fn layer_of(title: &str, layer: Id) -> bool {
    layer == state_id(title) || layer == max_id(title)
}

fn seen_id() -> Id {
    Id::unique("jd-win-seen")
}

impl<'a> Win<'a> {
    pub fn new(title: impl Into<String>) -> Self {
        let title = title.into();
        let inner = Window::new(title.clone()).id(state_id(&title)).collapsible(false);
        Self { title, inner, modal: true }
    }

    /// Whether the window is modal (it is, unless said otherwise).
    pub fn modal(mut self, on: bool) -> Self {
        self.modal = on;
        self
    }

    pub fn default_size(mut self, size: Vec2) -> Self {
        self.inner = self.inner.default_size(size);
        self
    }

    pub fn collapsible(mut self, on: bool) -> Self {
        self.inner = self.inner.collapsible(on);
        self
    }

    pub fn default_width(mut self, w: f32) -> Self {
        self.inner = self.inner.default_width(w);
        self
    }

    pub fn default_pos(mut self, p: impl Into<Pos2>) -> Self {
        self.inner = self.inner.default_pos(p);
        self
    }

    pub fn open(mut self, open: &'a mut bool) -> Self {
        self.inner = self.inner.open(open);
        self
    }

    pub fn show<R>(self, ctx: &Context, add: impl FnOnce(&mut Ui) -> R) -> Option<InnerResponse<Option<R>>> {
        let Win { title, inner, modal } = self;
        let id = state_id(&title);
        let mut st: St = ctx.data(|d| d.get_temp(id)).unwrap_or_default();
        ctx.data_mut(|d| {
            let s = d.get_temp_mut_or_default::<Seen>(seen_id());
            s.now.push(title.clone());
            if !s.known.contains(&title) {
                s.known.push(title.clone());
            }
        });
        if st.min {
            ctx.data_mut(|d| d.insert_temp(id, st));
            return None;
        }
        let screen = ctx.content_rect();
        let mut w = inner;
        // maximised, a window is its own Area (so the window as it was is still there to go back to), at the
        // frame's corner, as large as its content is told to be: an egui window is as big as what it shows
        let mut fill = None;
        if st.max {
            let m = ctx.global_style().spacing.window_margin;
            fill = Some(screen.size() - Vec2::splat(12.0) - Vec2::new(m.sum().x, m.sum().y + 28.0));
            w = w.id(max_id(&title)).current_pos(screen.min + Vec2::splat(6.0));
        }
        let (mut min, mut max) = (false, false);
        let maximised = st.max;
        let (t1, t2) = (title.clone(), title.clone());
        let r = w.show(ctx, |ui| {
            ui.horizontal(|ui| {
                min = icon_button(ui, &format!("Minimize {} to the tray", t1.to_lowercase()), Icon::Minimize).clicked();
                let a = if maximised { format!("Restore the size of {}", t2.to_lowercase()) } else { format!("Maximize {}", t2.to_lowercase()) };
                max = icon_button(ui, &a, if maximised { Icon::Restore } else { Icon::Maximize }).clicked();
            });
            if let Some(size) = fill {
                ui.set_min_size(size);
            }
            add(ui)
        });
        if let Some(ir) = &r {
            let rect = ir.response.rect;
            let bar = Rect::from_min_size(rect.min, Vec2::new(rect.width(), 28.0));
            let dbl = ctx.input(|i| i.pointer.button_double_clicked(egui::PointerButton::Primary) && i.pointer.interact_pos().is_some_and(|p| bar.contains(p)));
            let over = ctx.input(|i| i.pointer.interact_pos()).and_then(|p| ctx.layer_id_at(p)) == Some(ir.response.layer_id);
            if dbl && over {
                max = true;
            }
            let frame = ctx.cumulative_frame_nr();
            if frame != st.frame {
                if min {
                    st.min = true;
                    st.frame = frame;
                } else if max {
                    st.max = !st.max;
                    st.frame = frame;
                }
            }
        }
        ctx.data_mut(|d| d.insert_temp(id, st));
        // a modal window is where Tab stays (egui limits the focus and the pointer to the top modal
        // layer and what is above it)
        if modal && let Some(ir) = &r {
            let layer = ir.response.layer_id;
            ctx.memory_mut(|m| m.set_modal_layer(layer));
        }
        r
    }
}

/// A window an opener asks for again while it sits in the tray comes back out of it (the classic's
/// `dlgShow`).
pub fn show_again(ctx: &Context, title: &str) {
    ctx.data_mut(|d| {
        if let Some(s) = d.get_temp::<St>(state_id(title))
            && s.min
        {
            d.insert_temp(state_id(title), St { min: false, ..s });
        }
    });
}

#[derive(Clone, Copy)]
enum Icon {
    Minimize,
    Maximize,
    Restore,
}

/// A small square button drawn from lines (the program's font has no glyph for these).
fn icon_button(ui: &mut Ui, aria: &str, icon: Icon) -> Response {
    let (rect, r) = ui.allocate_exact_size(Vec2::new(22.0, 20.0), Sense::click());
    let a = aria.to_string();
    r.widget_info(move || WidgetInfo::labeled(Role::Button, true, a.clone()));
    let v = ui.style().interact(&r);
    ui.painter().rect_filled(rect, 0.0, v.weak_bg_fill);
    let stroke = Stroke::new(1.5, v.fg_stroke.color);
    let c = rect.center();
    match icon {
        Icon::Minimize => {
            ui.painter().line_segment([c + Vec2::new(-5.0, 4.0), c + Vec2::new(5.0, 4.0)], stroke);
        }
        Icon::Maximize => {
            ui.painter().add(Shape::rect_stroke(Rect::from_center_size(c, Vec2::splat(10.0)), 0.0, stroke, egui::StrokeKind::Inside));
        }
        Icon::Restore => {
            ui.painter().add(Shape::rect_stroke(Rect::from_center_size(c + Vec2::new(-1.5, 1.5), Vec2::splat(8.0)), 0.0, stroke, egui::StrokeKind::Inside));
            ui.painter().add(Shape::rect_stroke(Rect::from_center_size(c + Vec2::new(1.5, -1.5), Vec2::splat(8.0)), 0.0, stroke, egui::StrokeKind::Inside));
        }
    }
    r.on_hover_text(aria)
}

/// Where a window is on screen (`None` when it has not been drawn).
pub fn rect_of(ctx: &Context, title: &str) -> Option<Rect> {
    let max = ctx.data(|d| d.get_temp::<St>(state_id(title))).is_some_and(|s| s.max);
    ctx.memory(|m| m.area_rect(if max { max_id(title) } else { state_id(title) }))
}

/// Whether a window is minimised to the tray.
pub fn is_minimised(ctx: &Context, title: &str) -> bool {
    ctx.data(|d| d.get_temp::<St>(state_id(title))).is_some_and(|s| s.min)
}

/// What the tray shows after a frame's windows: a chip for each minimised window, and the end
/// of the track of any window that has closed.
pub fn tray(ctx: &Context) {
    let seen: Seen = ctx.data_mut(|d| std::mem::take(d.get_temp_mut_or_default::<Seen>(seen_id())));
    let mut known = seen.known.clone();
    // a window that was not drawn this frame has closed: it forgets that it was minimised or maximised
    for t in seen.known.iter().filter(|t| !seen.now.contains(t)) {
        ctx.data_mut(|d| d.remove::<St>(state_id(t)));
        known.retain(|k| k != t);
    }
    ctx.data_mut(|d| d.insert_temp(seen_id(), Seen { now: Vec::new(), known }));
    let chips: Vec<String> = seen.now.iter().filter(|t| ctx.data(|d| d.get_temp::<St>(state_id(t))).is_some_and(|s| s.min)).cloned().collect();
    if chips.is_empty() {
        return;
    }
    egui::Area::new(Id::unique("jd-win-tray")).anchor(Align2::LEFT_BOTTOM, [12.0, -12.0]).order(egui::Order::Foreground).show(ctx, |ui| {
        egui::Frame::popup(ui.style()).show(ui, |ui| {
            ui.horizontal(|ui| {
                for t in &chips {
                    let b = ui.button(egui::RichText::new(t).small());
                    let mut cs = t.chars();
                    let a = format!("Restore {}{}", cs.next().map(|c| c.to_string()).unwrap_or_default(), cs.as_str().to_lowercase());
                    b.widget_info(move || WidgetInfo::labeled(Role::Button, true, a.clone()));
                    if b.clicked() {
                        ctx.data_mut(|d| d.get_temp_mut_or_default::<St>(state_id(t)).min = false);
                    }
                }
            });
        });
    });
}

/// RESET LAYOUT: every window out of the tray and back to its normal size (`Page::reset_layout`
/// puts their places back).
pub fn forget_all(ctx: &Context) {
    let known: Vec<String> = ctx.data(|d| d.get_temp::<Seen>(seen_id())).map(|s| s.known).unwrap_or_default();
    for t in known {
        ctx.data_mut(|d| d.remove::<St>(state_id(&t)));
    }
}
