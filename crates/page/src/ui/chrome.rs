//! The classic's window chrome (its `WIN.DLG` mechanism) for the floating windows: a window
//! moves by its title bar, is sized by any edge or corner (egui's own handles), is maximised
//! and restored by a double click on the title bar or the maximise button, and is minimised to
//! the tray (bottom left) where a chip restores it. A window that closes leaves the tray; one an
//! opener asks for again comes out of it (`show_again`). A modal window (all but the first-cut
//! checklist and the piece label card) keeps Tab to itself.
//!
//! The title bar is the page's own (the classic's `.jdw-bar`): the title at the left, MINIMIZE,
//! MAXIMIZE and (for a window with a close) CLOSE at the right, drawn as the first row of the
//! window with egui's own bar switched off (it holds no room for more than its own close). A modal
//! window has the classic's backdrop: a dim layer under it that takes every click outside the
//! window (two windows close on it, as the classic's picker and job list do). A window is as tall
//! as its content and no taller than the screen: what does not fit scrolls.
//!
//! Differences, on purpose: the window's height is not set by dragging an edge (egui sizes a
//! window to what it shows; the classic keeps a dragged height); a non-modal window opened from a
//! modal one is not kept below it.

use egui::{Align2, Color32, Context, Id, InnerResponse, LayerId, Order, Pos2, Rect, Response, Role, Sense, Shape, Stroke, TextStyle, Ui, UiBuilder, Vec2, WidgetInfo, Window};

/// The classic's backdrop colour (its `.dialog-backdrop`): ink at 45 percent.
const SCRIM: Color32 = Color32::from_rgba_premultiplied(13, 14, 14, 115);

/// The page's floating window: `egui::Window` with the classic's chrome added.
pub struct Win<'a> {
    title: String,
    inner: Window<'a>,
    /// A modal window holds the keyboard and the pointer: Tab stays inside the top one (the classic's `modal` windows; the checklist and the piece label
    /// card are not).
    modal: bool,
    /// The window's own close (its title bar then has a close button, as egui's did).
    open: Option<&'a mut bool>,
    /// A click on the backdrop closes the window (the classic's picker and job list).
    light_dismiss: bool,
    /// The caller gave the window a height.
    sized_h: bool,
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
        Self { title, inner, modal: true, open: None, light_dismiss: false, sized_h: false }
    }

    /// Whether the window is modal (it is, unless said otherwise).
    pub fn modal(mut self, on: bool) -> Self {
        self.modal = on;
        self
    }

    pub fn default_size(mut self, size: Vec2) -> Self {
        self.inner = self.inner.default_size(size);
        self.sized_h = true;
        self
    }

    /// A click on the backdrop closes the window (needs `open`).
    pub fn light_dismiss(mut self) -> Self {
        self.light_dismiss = true;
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
        self.open = Some(open);
        self
    }

    pub fn show<R>(self, ctx: &Context, add: impl FnOnce(&mut Ui) -> R) -> Option<InnerResponse<Option<R>>> {
        let Win { title, inner, modal, open, light_dismiss, sized_h } = self;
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
        let wid = if st.max { max_id(&title) } else { id };
        let mut open = open;
        // the classic's backdrop: a dim layer just under a modal window that takes the clicks outside it
        if modal {
            let bd = backdrop(ctx, &title, screen);
            ctx.set_sublayer(LayerId::new(Order::Middle, backdrop_id(&title)), LayerId::new(Order::Middle, wid));
            if bd.clicked()
                && light_dismiss
                && let Some(o) = open.as_mut()
            {
                **o = false;
            }
        }
        // the page's own title bar, so egui's is off; a window whose caller gave no height may be as tall as the screen
        let mut w = inner.title_bar(false);
        if !sized_h {
            w = w.default_height((screen.height() - 16.0).max(120.0));
        }
        // maximised, a window is its own Area (so the window as it was is still there to go back to), at the
        // frame's corner, as large as its content is told to be: an egui window is as big as what it shows
        if st.max {
            w = w.id(max_id(&title)).current_pos(screen.min + Vec2::splat(6.0));
        }
        let (mut min, mut max, mut close) = (false, false, false);
        let mut bar = Rect::NOTHING;
        let mut buttons = [Rect::NOTHING; 3];
        let maximised = st.max;
        let closable = open.is_some();
        let (t1, t2) = (title.clone(), title.clone());
        let r = w.show(ctx, |ui| {
            let b = title_bar(ui, &t1, &t2, maximised, closable);
            (min, max, close, bar, buttons) = (b.min, b.max, b.close, b.rect, b.buttons);
            // a drag on the body does not move the window (the classic moves it by the title bar only)
            if let Some(prev) = ui.ctx().memory(|m| m.area_rect(wid)) {
                let body = Rect::from_min_max(Pos2::new(prev.min.x, b.rect.max.y), prev.max);
                if body.is_positive() {
                    ui.interact(body, ui.scope_id().with("jd-win-sink"), Sense::drag());
                }
            }
            // what the window may take of the screen: its frame, the bar and the gap under it are not the content's
            let style = ui.ctx().global_style();
            let m = style.spacing.window_margin;
            let extra = m.sum().y + 2.0 * style.visuals.window_stroke.width + ui.min_rect().height() + ui.spacing().item_spacing.y;
            let (cap, fill) = if maximised {
                let f = screen.size() - Vec2::splat(12.0) - Vec2::new(m.sum().x, extra);
                (f.y, Some(f))
            } else {
                ((screen.height() - 16.0 - extra).max(60.0), None)
            };
            if let Some(f) = fill {
                // at once, so a maximised window is its size in the first frame (the scroll area learns it a frame later)
                ui.set_min_size(Vec2::new(f.x, f.y + ui.min_rect().height() + ui.spacing().item_spacing.y));
            }
            // what the content may fill is what the window has: the scroll area would otherwise offer
            // the width it measured last frame, and content that fills it keeps growing
            let width = ui.available_width();
            egui::ScrollArea::vertical()
                .id_salt("jd-win-body")
                .max_height(cap)
                .auto_shrink([false, true])
                .show(ui, |ui| {
                    ui.set_max_width(width);
                    if let Some(size) = fill {
                        ui.set_min_size(size);
                    }
                    add(ui)
                })
                .inner
        });
        if let Some(ir) = &r {
            // the bar and the frame's edge above it
            let strip = Rect::from_min_max(ir.response.rect.min, Pos2::new(ir.response.rect.max.x, bar.max.y));
            let dbl = ctx.input(|i| i.pointer.button_double_clicked(egui::PointerButton::Primary) && i.pointer.interact_pos().is_some_and(|p| strip.contains(p) && !buttons.iter().any(|b| b.contains(p))));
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
            if close && let Some(o) = open {
                *o = false;
            }
        }
        ctx.data_mut(|d| d.insert_temp(id, st));
        // a modal window is where Tab stays (egui limits the focus to the top modal layer and what is above it)
        if modal && let Some(ir) = &r {
            let layer = ir.response.layer_id;
            ctx.memory_mut(|m| m.set_modal_layer(layer));
        }
        r
    }
}

fn backdrop_id(title: &str) -> Id {
    Id::unique(("jd-win-backdrop", title))
}

/// The dim layer under a modal window: the screen, taking every click and drag that is not on the
/// window (the same way egui's own modal takes them), so nothing behind the window answers.
fn backdrop(ctx: &Context, title: &str, screen: Rect) -> Response {
    egui::Area::new(backdrop_id(title))
        .order(Order::Middle)
        .fixed_pos(screen.min)
        .interactable(true)
        .sense(Sense::hover())
        .show(ctx, |ui| {
            let mut b = ui.new_child(UiBuilder::new().sense(Sense::CLICK | Sense::DRAG).max_rect(screen));
            b.set_min_size(screen.size());
            ui.painter().rect_filled(screen, 0.0, SCRIM);
            b.response()
        })
        .inner
}

/// What the title bar gave back.
struct Bar {
    rect: Rect,
    min: bool,
    max: bool,
    close: bool,
    /// Where the buttons are (a double click on one is not a double click on the bar).
    buttons: [Rect; 3],
}

/// The title bar (the classic's `.jdw-bar`): the title at the left, the buttons at the right. It is
/// as wide as the window is told to be (what the window had last frame), never wider.
fn title_bar(ui: &mut Ui, title: &str, lower: &str, maximised: bool, closable: bool) -> Bar {
    let font = TextStyle::Heading.resolve(ui.style());
    let color = ui.visuals().strong_text_color();
    let galley = ui.painter().layout_no_wrap(title.to_string(), font, color);
    let gap = ui.spacing().item_spacing.x;
    let (bw, bh, pad) = (22.0, 20.0, 6.0);
    let n = if closable { 3.0 } else { 2.0 };
    let natural = pad * 2.0 + galley.size().x + gap * 2.0 + n * (bw + gap);
    let h = galley.size().y.max(bh) + 6.0;
    let (rect, _) = ui.allocate_exact_size(Vec2::new(ui.available_width().max(natural), h), Sense::hover());
    let v = ui.visuals().widgets.noninteractive;
    ui.painter().rect_filled(rect, 0.0, v.weak_bg_fill);
    ui.painter().hline(rect.x_range(), rect.max.y, v.bg_stroke);
    ui.painter().galley(Pos2::new(rect.min.x + pad, rect.center().y - galley.size().y / 2.0), galley, color);
    let lower = lower.to_lowercase();
    let y = rect.center().y - bh / 2.0;
    let mut x = rect.max.x - pad - bw;
    let mut buttons = [Rect::NOTHING; 3];
    let mut place = |k: usize, x: &mut f32| {
        let r = Rect::from_min_size(Pos2::new(*x, y), Vec2::new(bw, bh));
        *x -= bw + gap;
        buttons[k] = r;
        r
    };
    let close = closable && {
        let r = place(2, &mut x);
        icon_button(ui, r, "close", "Close window", Icon::Close).clicked()
    };
    let rm = place(1, &mut x);
    let max = icon_button(ui, rm, "max", &if maximised { format!("Restore the size of {lower}") } else { format!("Maximize {lower}") }, if maximised { Icon::Restore } else { Icon::Maximize }).clicked();
    let rn = place(0, &mut x);
    let min = icon_button(ui, rn, "min", &format!("Minimize {lower} to the tray"), Icon::Minimize).clicked();
    Bar { rect, min, max, close, buttons }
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
    Close,
}

/// A small square button drawn from lines (the program's font has no glyph for these), in `rect`.
fn icon_button(ui: &mut Ui, rect: Rect, key: &str, aria: &str, icon: Icon) -> Response {
    let r = ui.interact(rect, ui.scope_id().with(("jd-win-btn", key)), Sense::click());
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
        Icon::Close => {
            ui.painter().line_segment([c + Vec2::new(-5.0, -5.0), c + Vec2::new(5.0, 5.0)], stroke);
            ui.painter().line_segment([c + Vec2::new(-5.0, 5.0), c + Vec2::new(5.0, -5.0)], stroke);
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
