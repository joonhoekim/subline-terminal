//! A precision touchpad through DirectManipulation, as on macOS: two fingers move the page as one
//! finger on a screen would and a pinch magnifies the view. The viewport is only a gauge: its
//! transform is what the fingers did since the gesture began, put back when it ends, and its own
//! sliding after (inertia) is not asked for.

use std::{
    cell::{Cell, RefCell},
    rc::Rc,
};

use windows::{
    Win32::{
        Foundation::{HWND, RECT},
        Graphics::DirectManipulation::*,
        System::Com::{CLSCTX_INPROC_SERVER, COINIT_APARTMENTTHREADED, CoCreateInstance, CoInitializeEx},
    },
    core::{Ref, Result, implement},
};

/// What the fingers on the touchpad did.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Gesture {
    /// Two fingers began to move the page.
    Begin,
    /// They moved it this far since they began, pixels.
    Pan(f64, f64),
    /// They were lifted.
    Lift,
    MagnifyBegin,
    /// `by` more of the size (0.1 is a tenth bigger).
    Magnify(f64),
    MagnifyEnd,
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
enum Phase {
    #[default]
    Idle,
    Panning,
    Pinching,
    /// Lifted while DirectManipulation still slides on: left out until it is ready again.
    Lifted,
}

/// The viewport's states and transforms, as gestures.
#[derive(Debug)]
pub struct Gestures {
    phase: Phase,
    scale: f32,
    at: (f32, f32),
    origin: (f32, f32),
    pub out: Vec<Gesture>,
}

impl Default for Gestures {
    fn default() -> Self {
        Self { phase: Phase::Idle, scale: 1.0, at: (0.0, 0.0), origin: (0.0, 0.0), out: Vec::new() }
    }
}

fn near(a: f32, b: f32) -> bool {
    (a - b).abs() < 1e-5 * a.abs().max(b.abs()).max(1e-5)
}

impl Gestures {
    /// The content's transform: a 2×3 matrix, the scale first and the offset last.
    pub fn content(&mut self, m: [f32; 6]) {
        let (scale, at) = (m[0], (m[4], m[5]));
        if scale == 0.0 || (near(scale, self.scale) && at == self.at) {
            return;
        }
        match self.phase {
            Phase::Lifted => {}
            Phase::Pinching => {
                if !near(scale, self.scale) {
                    self.out.push(Gesture::Magnify((scale / self.scale - 1.0) as f64));
                }
            }
            _ if !near(scale, 1.0) => {
                self.phase = Phase::Pinching;
                self.out.push(Gesture::MagnifyBegin);
                self.out.push(Gesture::Magnify((scale / self.scale - 1.0) as f64));
            }
            Phase::Idle => {
                self.phase = Phase::Panning;
                self.origin = self.at;
                self.out.push(Gesture::Begin);
                self.out.push(Gesture::Pan((at.0 - self.origin.0) as f64, (at.1 - self.origin.1) as f64));
            }
            Phase::Panning => self.out.push(Gesture::Pan((at.0 - self.origin.0) as f64, (at.1 - self.origin.1) as f64)),
        }
        self.scale = scale;
        self.at = at;
    }

    /// The viewport's state changed; true when its transform is to be put back.
    pub fn status(&mut self, current: DIRECTMANIPULATION_STATUS) -> bool {
        match current {
            DIRECTMANIPULATION_RUNNING if self.phase == Phase::Lifted => self.phase = Phase::Idle,
            DIRECTMANIPULATION_INERTIA => {
                self.end();
                self.phase = Phase::Lifted;
            }
            DIRECTMANIPULATION_READY | DIRECTMANIPULATION_ENABLED => {
                self.end();
                self.phase = Phase::Idle;
                let moved = self.scale != 1.0 || self.at != (0.0, 0.0);
                (self.scale, self.at) = (1.0, (0.0, 0.0));
                return moved;
            }
            _ => {}
        }
        false
    }

    fn end(&mut self) {
        match self.phase {
            Phase::Panning => self.out.push(Gesture::Lift),
            Phase::Pinching => self.out.push(Gesture::MagnifyEnd),
            _ => {}
        }
    }
}

struct Shared {
    gestures: RefCell<Gestures>,
    /// DirectManipulation is moving the viewport: it wants `update` every frame.
    interacting: Cell<bool>,
    size: Cell<(u32, u32)>,
    /// Told when there are gestures to take.
    wake: Box<dyn Fn()>,
}

impl Shared {
    fn woken(&self, f: impl FnOnce(&mut Gestures) -> bool) -> bool {
        let mut gestures = self.gestures.borrow_mut();
        let had = !gestures.out.is_empty();
        let r = f(&mut gestures);
        let wake = !had && !gestures.out.is_empty();
        drop(gestures);
        if wake {
            (self.wake)();
        }
        r
    }
}

#[implement(IDirectManipulationViewportEventHandler, IDirectManipulationInteractionEventHandler)]
struct Handler(Rc<Shared>);

impl IDirectManipulationViewportEventHandler_Impl for Handler_Impl {
    fn OnViewportStatusChanged(
        &self,
        viewport: Ref<IDirectManipulationViewport>,
        current: DIRECTMANIPULATION_STATUS,
        _: DIRECTMANIPULATION_STATUS,
    ) -> Result<()> {
        match current {
            DIRECTMANIPULATION_RUNNING => self.0.interacting.set(true),
            DIRECTMANIPULATION_READY => self.0.interacting.set(false),
            _ => {}
        }
        if self.0.woken(|g| g.status(current))
            && let Some(viewport) = viewport.as_ref()
        {
            let (w, h) = self.0.size.get();
            // Safety: the viewport that asked, put back as it was.
            unsafe { viewport.ZoomToRect(0.0, 0.0, w as f32, h as f32, false)? };
        }
        Ok(())
    }

    fn OnViewportUpdated(&self, _: Ref<IDirectManipulationViewport>) -> Result<()> {
        Ok(())
    }

    fn OnContentUpdated(&self, _: Ref<IDirectManipulationViewport>, content: Ref<IDirectManipulationContent>) -> Result<()> {
        let Some(content) = content.as_ref() else { return Ok(()) };
        let mut m = [0.0f32; 6];
        // Safety: as long a matrix as said.
        unsafe { content.GetContentTransform(&mut m)? };
        self.0.woken(|g| {
            g.content(m);
            false
        });
        Ok(())
    }
}

impl IDirectManipulationInteractionEventHandler_Impl for Handler_Impl {
    fn OnInteraction(&self, _: Ref<IDirectManipulationViewport2>, interaction: DIRECTMANIPULATION_INTERACTION_TYPE) -> Result<()> {
        match interaction {
            DIRECTMANIPULATION_INTERACTION_BEGIN => self.0.interacting.set(true),
            DIRECTMANIPULATION_INTERACTION_END => self.0.interacting.set(false),
            _ => return Ok(()),
        }
        (self.0.wake)();
        Ok(())
    }
}

pub struct Touchpad {
    hwnd: HWND,
    manager: IDirectManipulationManager,
    updates: IDirectManipulationUpdateManager,
    viewport: IDirectManipulationViewport,
    shared: Rc<Shared>,
}

impl Touchpad {
    /// DirectManipulation for the window, of the client area's pixels; none where it is not.
    pub fn new(hwnd: HWND, size: (u32, u32), wake: impl Fn() + 'static) -> Result<Self> {
        // Safety: COM on the window's thread, and DirectManipulation's objects for its window.
        unsafe {
            let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
            let manager: IDirectManipulationManager = CoCreateInstance(&DirectManipulationManager, None, CLSCTX_INPROC_SERVER)?;
            let updates: IDirectManipulationUpdateManager = manager.GetUpdateManager()?;
            let viewport: IDirectManipulationViewport = manager.CreateViewport(None::<&IDirectManipulationFrameInfoProvider>, hwnd)?;
            viewport.ActivateConfiguration(
                DIRECTMANIPULATION_CONFIGURATION_INTERACTION
                    | DIRECTMANIPULATION_CONFIGURATION_TRANSLATION_X
                    | DIRECTMANIPULATION_CONFIGURATION_TRANSLATION_Y
                    | DIRECTMANIPULATION_CONFIGURATION_SCALING,
            )?;
            viewport.SetViewportOptions(DIRECTMANIPULATION_VIEWPORT_OPTIONS_MANUALUPDATE)?;
            let shared = Rc::new(Shared { gestures: RefCell::default(), interacting: Cell::new(false), size: Cell::new(size), wake: Box::new(wake) });
            let handler: IDirectManipulationViewportEventHandler = Handler(shared.clone()).into();
            viewport.AddEventHandler(Some(hwnd), &handler)?;
            let touchpad = Self { hwnd, manager, updates, viewport, shared };
            touchpad.resize(size);
            touchpad.manager.Activate(hwnd)?;
            touchpad.viewport.Enable()?;
            touchpad.updates.Update(None::<&IDirectManipulationFrameInfoProvider>)?;
            Ok(touchpad)
        }
    }

    /// A touchpad's contact began on the window (`DM_POINTERHITTEST`): the viewport takes it.
    pub fn contact(&self, pointer: u32) {
        // Safety: a plain call of the viewport's.
        let _ = unsafe { self.viewport.SetContact(pointer) };
    }

    pub fn interacting(&self) -> bool {
        self.shared.interacting.get()
    }

    /// DirectManipulation's frame: it moves the viewport, telling the handler.
    pub fn update(&self) {
        // Safety: a plain call of the update manager's.
        let _ = unsafe { self.updates.Update(None::<&IDirectManipulationFrameInfoProvider>) };
    }

    pub fn take(&self) -> Vec<Gesture> {
        std::mem::take(&mut self.shared.gestures.borrow_mut().out)
    }

    pub fn resize(&self, (w, h): (u32, u32)) {
        self.shared.size.set((w, h));
        let rect = RECT { left: 0, top: 0, right: w as i32, bottom: h as i32 };
        // Safety: plain calls of the viewport's.
        unsafe {
            let _ = self.viewport.Stop();
            let _ = self.viewport.SetViewportRect(&rect);
        }
    }
}

impl Drop for Touchpad {
    fn drop(&mut self) {
        // Safety: the viewport let go, and DirectManipulation for this window.
        unsafe {
            let _ = self.viewport.Abandon();
            let _ = self.manager.Deactivate(self.hwnd);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{Gesture::*, Gestures};
    use windows::Win32::Graphics::DirectManipulation::*;

    fn at(x: f32, y: f32) -> [f32; 6] {
        [1.0, 0.0, 0.0, 1.0, x, y]
    }

    fn scaled(s: f32) -> [f32; 6] {
        [s, 0.0, 0.0, s, 3.0, -2.0]
    }

    #[test]
    fn two_fingers_move_from_where_they_began_and_lift() {
        let mut g = Gestures::default();
        assert!(!g.status(DIRECTMANIPULATION_RUNNING));
        g.content(at(0.0, 0.0));
        g.content(at(0.0, 10.0));
        g.content(at(-2.0, 25.0));
        g.content(at(-2.0, 25.0));
        assert!(g.status(DIRECTMANIPULATION_READY));
        assert_eq!(g.out, [Begin, Pan(0.0, 10.0), Pan(-2.0, 25.0), Lift]);
        g.out.clear();
        // Put back: the viewport's way there and its second ready are nothing.
        g.content(at(0.0, 0.0));
        assert!(!g.status(DIRECTMANIPULATION_READY));
        assert!(g.out.is_empty());
        g.content(at(4.0, 0.0));
        assert_eq!(g.out, [Begin, Pan(4.0, 0.0)]);
    }

    #[test]
    fn a_pinch_magnifies_by_each_step_and_takes_over_a_pan() {
        let mut g = Gestures::default();
        g.content(at(0.0, 3.0));
        g.content(scaled(1.25));
        g.content(scaled(1.5));
        g.content(scaled(1.0));
        g.content([1.0, 0.0, 0.0, 1.0, 40.0, 40.0]);
        assert!(g.status(DIRECTMANIPULATION_READY));
        let rounded: Vec<_> = g.out.iter().map(|g| if let Magnify(by) = g { Magnify((by * 1e4).round() / 1e4) } else { *g }).collect();
        assert_eq!(rounded, [Begin, Pan(0.0, 3.0), MagnifyBegin, Magnify(0.25), Magnify(0.2), Magnify(-0.3333), MagnifyEnd]);
    }

    #[test]
    fn directmanipulations_own_sliding_is_left_out() {
        let mut g = Gestures::default();
        g.content(at(0.0, 10.0));
        g.status(DIRECTMANIPULATION_INERTIA);
        g.content(at(0.0, 30.0));
        assert_eq!(g.out, [Begin, Pan(0.0, 10.0), Lift]);
        g.out.clear();
        // Fingers down again while it slid: a gesture from there.
        g.status(DIRECTMANIPULATION_RUNNING);
        g.content(at(0.0, 35.0));
        assert_eq!(g.out, [Begin, Pan(0.0, 5.0)]);
        assert!(g.status(DIRECTMANIPULATION_READY));
    }

    #[test]
    fn a_zero_scale_is_nothing() {
        let mut g = Gestures::default();
        g.content([0.0; 6]);
        assert!(g.out.is_empty());
    }
}
