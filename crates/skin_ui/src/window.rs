//! Live winit + softbuffer surface + event loop. Thin glue: it translates winit input
//! into `Hotspot` state transitions, runs the `SoundPlayer` on the resulting effects,
//! invokes `on_action` when a hotspot fires, and presents `SkinnedWindow::render()`.
//!
//! softbuffer 0.4 exposes a fully-safe surface API (the raw handles come from
//! `Rc<Window>` via `raw-window-handle` blanket impls), so this module needs no `unsafe`.
use crate::app::{Flow, SkinnedWindow};
use crate::audio::SoundPlayer;
use crate::text::TextRenderer;
use std::num::NonZeroU32;
use std::rc::Rc;
use winit::application::ApplicationHandler;
use winit::event::{ElementState, MouseButton, WindowEvent};
use winit::event_loop::{ActiveEventLoop, EventLoop};
use winit::window::{Window, WindowId};

/// Open the skinned window and run the event loop until a fired action returns `Flow::Close`
/// (or the OS requests close). Blocks the calling thread.
pub fn run<A: Clone, S: SoundPlayer, F: FnMut(A) -> Flow>(
    win: SkinnedWindow<A>,
    text: TextRenderer,
    sound: S,
    on_action: F,
) {
    let event_loop = EventLoop::new().expect("event loop");
    let mut app = Driver {
        win,
        text,
        sound,
        on_action,
        mouse: (0, 0),
        down: false,
        gfx: None,
        started: false,
    };
    event_loop.run_app(&mut app).expect("run");
}

struct Gfx {
    window: Rc<Window>,
    surface: softbuffer::Surface<Rc<Window>, Rc<Window>>,
}

struct Driver<A, S, F> {
    win: SkinnedWindow<A>,
    text: TextRenderer,
    sound: S,
    on_action: F,
    mouse: (i32, i32),
    down: bool,
    gfx: Option<Gfx>,
    started: bool,
}

impl<A: Clone, S: SoundPlayer, F: FnMut(A) -> Flow> ApplicationHandler for Driver<A, S, F> {
    fn resumed(&mut self, el: &ActiveEventLoop) {
        let (w, h) = (self.win.background.w, self.win.background.h);
        let attrs = Window::default_attributes()
            .with_decorations(false)
            .with_transparent(true)
            .with_resizable(false)
            .with_title(self.win.title.clone())
            .with_inner_size(winit::dpi::PhysicalSize::new(w, h));
        let window = Rc::new(el.create_window(attrs).expect("window"));
        let context = softbuffer::Context::new(window.clone()).expect("ctx");
        let mut surface = softbuffer::Surface::new(&context, window.clone()).expect("surface");
        surface
            .resize(
                NonZeroU32::new(w.max(1)).unwrap(),
                NonZeroU32::new(h.max(1)).unwrap(),
            )
            .unwrap();
        self.gfx = Some(Gfx { window, surface });
        if !self.started {
            self.started = true;
            if let Some(p) = &self.win.start_sound {
                self.sound.play_oneshot(p);
            }
        }
    }

    fn window_event(&mut self, el: &ActiveEventLoop, _id: WindowId, ev: WindowEvent) {
        match ev {
            WindowEvent::CloseRequested => el.exit(),
            WindowEvent::CursorMoved { position, .. } => {
                self.mouse = (position.x as i32, position.y as i32);
                self.dispatch_move();
                self.request_redraw();
            }
            WindowEvent::MouseInput {
                state,
                button: MouseButton::Left,
                ..
            } => {
                self.down = state == ElementState::Pressed;
                if self.down {
                    // window drag if pressed outside all hotspots but inside the window
                    let (x, y) = self.mouse;
                    let on_hotspot = self.win.hotspots.iter().any(|h| h.rect.contains(x, y));
                    if !on_hotspot {
                        if let Some(g) = &self.gfx {
                            let _ = g.window.drag_window();
                        }
                    }
                    self.dispatch_move();
                } else {
                    self.dispatch_release(el);
                }
                self.request_redraw();
            }
            WindowEvent::RedrawRequested => self.present(),
            _ => {}
        }
    }
}

impl<A: Clone, S: SoundPlayer, F: FnMut(A) -> Flow> Driver<A, S, F> {
    fn request_redraw(&self) {
        if let Some(g) = &self.gfx {
            g.window.request_redraw();
        }
    }

    fn dispatch_move(&mut self) {
        let (x, y) = self.mouse;
        let down = self.down;
        for h in &mut self.win.hotspots {
            let fx = h.on_mouse(x, y, down);
            if fx.play_over {
                if let Some(p) = &h.sounds.mouse_over {
                    self.sound.play_hover(p);
                }
            }
        }
    }

    fn dispatch_release(&mut self, el: &ActiveEventLoop) {
        let (x, y) = self.mouse;
        let mut fired: Option<A> = None;
        let mut click_snd: Option<std::path::PathBuf> = None;
        for h in &mut self.win.hotspots {
            let fx = h.on_release(x, y);
            if fx.play_click {
                click_snd = h.sounds.mouse_click.clone();
            }
            if fx.fire {
                fired = Some(h.action.clone());
            }
        }
        if let Some(p) = click_snd {
            self.sound.play_oneshot(&p);
        }
        if let Some(a) = fired {
            if (self.on_action)(a) == Flow::Close {
                el.exit();
            }
        }
    }

    fn present(&mut self) {
        let frame = self.win.render(&self.text);
        if let Some(g) = &mut self.gfx {
            let mut buf = g.surface.buffer_mut().unwrap();
            // Surface + frame are both sized to the background dimensions, so lengths match.
            // Pixels are 0xAARRGGBB, exactly what softbuffer expects.
            buf.copy_from_slice(&frame.px);
            buf.present().unwrap();
        }
    }
}
