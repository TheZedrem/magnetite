//! The keyboard finds its way back to the page under Wayland.
//!
//! There a page is a subsurface of the frame (ADR-0012), and Chromium alone
//! decides which of the two has the keyboard. It forgets the page: when the
//! window gets the keyboard back from another program, the frame has it,
//! and with it the sidebar or the top bar. A page's keys (space to play a
//! video) then do nothing until a click into the page.
//!
//! - A page that loses the keyboard to nothing of its own window (the frame,
//!   another page or panel, docked `DevTools`) lost it to another program,
//!   or to a window of ours above it such as the command bar: it is
//!   remembered (`page_lost_keyboard`), and gets the keyboard back when the
//!   frame is next activated (`frame_got_keyboard`). Not when a page
//!   clicked into on the way back has it already, nor when the sidebar is
//!   given the keyboard on purpose (`focus_sidebar`).
//! - The top bar and the developer bar have no field to type in: a press on
//!   one of them gives the keyboard to the page (`bar_pressed`), and the
//!   frame's own keyboard stays with the sidebar (`keyboard_off_the_bars`):
//!   the frame gives it back to the view that had it last whenever it is
//!   activated, wherever the click that activated it was.
//!
//! Under X11 a page is a window of its own, and the window manager gives
//! the keyboard back to the one that had it.

use cef::{ImplView, ImplWindow, View};

use crate::cef_app::runs_on_x11;
use crate::engine::{Engine, WindowId};
use crate::events::ContentId;

impl Engine {
    /// The keyboard goes to page or panel `had` if it is on screen, else to
    /// the one that had it last, else to the page in front. Only to one of
    /// the current window's: a page may have moved to another window since.
    pub(crate) fn keyboard_to_page(&self, had: Option<ContentId>) {
        let (last, here) = {
            let inner = self.lock();
            (inner.win.last_focused, inner.current)
        };
        let page = [had, last, self.top_page_id()]
            .into_iter()
            .flatten()
            .filter(|&id| self.lock().home_of(id) == here)
            .find_map(|id| {
                self.content_handles(id)
                    .filter(|(w, _)| w.is_visible() != 0)
            });
        if let Some((_, view)) = page {
            view.request_focus();
        }
    }

    /// Page `id`'s window is no longer the active one: remembered, unless
    /// the keyboard stayed in its window. Call it once the turn that said
    /// so is over (posted): by then the frame, page or `DevTools` it moved
    /// to is the active one.
    pub(crate) fn page_lost_keyboard(&self, id: ContentId) {
        if runs_on_x11() {
            return;
        }
        let home = self.lock().home_of(id);
        self.in_window(home, || {
            let stayed = self.keyboard_in_window();
            self.lock().win.keyboard_left = (!stayed).then_some(id);
        });
    }

    /// Whether the current window has the keyboard: its frame, one of its
    /// pages or panels, or their docked `DevTools`. Mini windows are
    /// windows of their own.
    fn keyboard_in_window(&self) -> bool {
        let (frame, pages) = {
            let inner = self.lock();
            let here = inner.current;
            let frame = inner.win.frame.as_ref().map(|f| f.window.clone());
            let pages: Vec<ContentId> = (inner.contents.iter())
                .filter(|(_, c)| c.home == here && c.mini.is_none())
                .map(|(id, _)| *id)
                .collect();
            (frame, pages)
        };
        let windows = pages.iter().flat_map(|&id| {
            let page = self.page_window(id);
            page.into_iter().chain(self.docked_windows(id))
        });
        frame.into_iter().chain(windows).any(|w| w.is_active() != 0)
    }

    /// Window `win`'s frame was activated: the page that lost the keyboard
    /// to another program gets it back, unless the frame lost it again in
    /// the meantime (a click into a page on the way back). Posted: the
    /// keyboard moves again, which is not for inside the activation, and a
    /// page that lost the keyboard in this turn has said so by then
    /// (`page_lost_keyboard`).
    pub(crate) fn frame_got_keyboard(win: WindowId) {
        if runs_on_x11() {
            return;
        }
        Engine::post(Box::new(move || {
            let engine = Engine::global();
            engine.in_window(win, || {
                let left = engine.lock().win.keyboard_left.take();
                let active = engine.frame_window().is_some_and(|w| w.is_active() != 0);
                if left.is_some() && active {
                    engine.keyboard_to_page(left);
                }
            });
        }));
    }

    /// A press on the top bar or the developer bar of the current window,
    /// told by the bar's page: the page gets the keyboard, the bars have
    /// nothing to type in. The bar's page says so because Chromium does not:
    /// a press that activates the frame gives the keyboard to the view of
    /// the frame that had it last, wherever the press was.
    pub fn bar_pressed(&self) {
        if runs_on_x11() {
            return;
        }
        // The frame keeps the sidebar as its own for the next activation.
        self.keyboard_off_the_bars();
        self.keyboard_to_page(None);
    }

    /// A bar of window `win` got the keyboard: a press on it (`bar_pressed`
    /// follows), or the frame gave it back on activation. Posted, as in
    /// `frame_got_keyboard`.
    pub(crate) fn bar_took_keyboard(win: WindowId) {
        if runs_on_x11() {
            return;
        }
        Engine::post(Box::new(move || {
            let engine = Engine::global();
            engine.in_window(win, || engine.keyboard_off_the_bars());
        }));
    }

    /// While a bar of the active frame has the keyboard: to the sidebar, or
    /// to the page if the sidebar cannot take it (hidden). The frame gives
    /// the keyboard to the view that had it last on every activation, also
    /// one by a press on the sidebar: left with a bar, the sidebar could not
    /// get it by a click.
    fn keyboard_off_the_bars(&self) {
        let frame = self.lock().win.frame.as_ref().map(|f| {
            let bars = [f.top_bar_view.clone(), f.dev_bar_view.clone()];
            (f.window.clone(), f.sidebar_view.clone(), bars)
        });
        let Some((window, sidebar, bars)) = frame else {
            return;
        };
        let on_bar = || {
            bars.iter()
                .flatten()
                .any(|bar| View::from(bar).has_focus() != 0)
        };
        if window.is_active() == 0 || !on_bar() {
            return;
        }
        sidebar.request_focus();
        if on_bar() {
            self.keyboard_to_page(None);
        }
    }
}
