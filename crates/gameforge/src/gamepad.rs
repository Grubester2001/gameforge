//! Game controllers: a background thread reads them and turns their buttons into the key
//! presses the keyboard navigation already understands, so every screen and board works
//! with a controller without knowing about one.
//!
//! | Controller                  | Key           | Does                                  |
//! |-----------------------------|---------------|---------------------------------------|
//! | D-pad or left stick         | Arrow keys    | Move the highlight on a board         |
//! | A (bottom face button)      | Enter         | Press the highlighted spot or button  |
//! | X (left face button)        | F             | The other action, such as a flag      |
//! | B (right face button)       | Escape        | Back                                  |
//! | Right / left shoulder       | Tab/Shift+Tab | Move between buttons                  |

use std::sync::mpsc::{self, Receiver, Sender};
use std::thread;

use eframe::egui::{Context, Event, Key, Modifiers, RawInput};
use gilrs::{Axis, Button, EventType, Gilrs};

/// How far a stick must lean to count as a press, as a fraction of its full travel.
const STICK_PRESS: f32 = 0.6;
/// How far back toward the middle a stick must come before it can press again.
const STICK_RELEASE: f32 = 0.3;

/// A key press made with a controller.
type Press = (Key, Modifiers);

/// Presses from the controllers, waiting for the next frame.
#[derive(Debug)]
pub struct Gamepads {
    presses: Receiver<Press>,
}

impl Gamepads {
    /// Start reading the controllers on a thread of their own, which asks `ctx` for a new
    /// frame after each press so the window responds at once even while idle. Controllers
    /// plugged in later are picked up too. Without controller support on the system the
    /// thread ends and nothing else changes.
    #[must_use]
    pub fn start(ctx: &Context) -> Self {
        let (sender, presses) = mpsc::channel();
        // Tests drive the app with simulated input alone, so they never read controllers.
        if !cfg!(test) {
            // `clone` copies a handle to the same context (it is shared, like an `Arc`).
            let ctx = ctx.clone();
            thread::spawn(move || read_controllers(&sender, &ctx));
        }
        Self { presses }
    }

    /// Add the controller presses since the last frame to `raw_input`, as key presses
    /// (each with its release).
    pub fn feed(&self, raw_input: &mut RawInput) {
        for (key, modifiers) in self.presses.try_iter() {
            raw_input
                .events
                .extend([true, false].map(|pressed| Event::Key {
                    key,
                    physical_key: None,
                    pressed,
                    repeat: false,
                    modifiers,
                }));
        }
    }
}

/// Read controller events until the window closes, sending each press to `sender`.
fn read_controllers(sender: &Sender<Press>, ctx: &Context) {
    let Ok(mut gilrs) = Gilrs::new() else {
        return;
    };
    let mut stick = Stick::default();
    loop {
        // Sleeps until something happens on a controller.
        let Some(event) = gilrs.next_event_blocking(None) else {
            continue;
        };
        let press = match event.event {
            EventType::ButtonPressed(button, _) => button_press(button),
            EventType::AxisChanged(axis, value, _) => stick.tilt(axis, value),
            // Releases, connections and the rest change nothing.
            _ => None,
        };
        if let Some(press) = press {
            // Sending fails once the window has closed: stop.
            if sender.send(press).is_err() {
                return;
            }
            ctx.request_repaint();
        }
    }
}

/// The key a controller button stands for, if any.
fn button_press(button: Button) -> Option<Press> {
    Some(match button {
        Button::DPadUp => (Key::ArrowUp, Modifiers::NONE),
        Button::DPadDown => (Key::ArrowDown, Modifiers::NONE),
        Button::DPadLeft => (Key::ArrowLeft, Modifiers::NONE),
        Button::DPadRight => (Key::ArrowRight, Modifiers::NONE),
        Button::South => (Key::Enter, Modifiers::NONE),
        Button::West => (Key::F, Modifiers::NONE),
        Button::East => (Key::Escape, Modifiers::NONE),
        // gilrs calls the shoulder buttons triggers, and the triggers below them "2".
        Button::RightTrigger => (Key::Tab, Modifiers::NONE),
        Button::LeftTrigger => (Key::Tab, Modifiers::SHIFT),
        _ => return None,
    })
}

/// The left stick, turned into arrow presses: one each time it leans past
/// [`STICK_PRESS`] along an axis, and another only after it comes back.
#[derive(Debug, Default)]
struct Stick {
    /// Whether each axis (across, then up and down) is leaning past the press point.
    leaning: [bool; 2],
}

impl Stick {
    /// Note that `axis` moved to `value` (from -1 to 1, up being positive), and return the
    /// arrow it presses, if any.
    fn tilt(&mut self, axis: Axis, value: f32) -> Option<Press> {
        let (index, arrows) = match axis {
            Axis::LeftStickX => (0, [Key::ArrowLeft, Key::ArrowRight]),
            Axis::LeftStickY => (1, [Key::ArrowDown, Key::ArrowUp]),
            _ => return None,
        };
        let leaning = &mut self.leaning[index];
        if *leaning {
            *leaning = value.abs() > STICK_RELEASE;
            return None;
        }
        *leaning = value.abs() >= STICK_PRESS;
        // `then` gives `Some(..)` only when the stick has just leaned far enough.
        leaning.then(|| (arrows[usize::from(value > 0.0)], Modifiers::NONE))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn buttons_stand_for_keys() {
        assert_eq!(
            button_press(Button::DPadLeft),
            Some((Key::ArrowLeft, Modifiers::NONE))
        );
        assert_eq!(
            button_press(Button::South),
            Some((Key::Enter, Modifiers::NONE))
        );
        assert_eq!(
            button_press(Button::LeftTrigger),
            Some((Key::Tab, Modifiers::SHIFT))
        );
        assert_eq!(button_press(Button::Mode), None);
    }

    #[test]
    fn the_stick_presses_once_per_lean() {
        let mut stick = Stick::default();

        assert_eq!(stick.tilt(Axis::LeftStickX, 0.4), None, "not far enough");
        assert_eq!(
            stick.tilt(Axis::LeftStickX, 0.9),
            Some((Key::ArrowRight, Modifiers::NONE))
        );
        assert_eq!(stick.tilt(Axis::LeftStickX, 1.0), None, "still leaning");
        assert_eq!(stick.tilt(Axis::LeftStickX, 0.5), None, "not back yet");
        assert_eq!(stick.tilt(Axis::LeftStickX, 0.1), None, "back");
        assert_eq!(
            stick.tilt(Axis::LeftStickX, -0.7),
            Some((Key::ArrowLeft, Modifiers::NONE))
        );
        assert_eq!(
            stick.tilt(Axis::LeftStickY, 0.8),
            Some((Key::ArrowUp, Modifiers::NONE)),
            "each axis on its own"
        );
        assert_eq!(stick.tilt(Axis::RightStickX, 1.0), None);
    }

    #[test]
    fn presses_reach_the_window_as_key_presses_and_releases() {
        let (sender, presses) = mpsc::channel();
        let gamepads = Gamepads { presses };
        sender
            .send((Key::ArrowDown, Modifiers::NONE))
            .expect("open channel");
        let mut raw_input = RawInput::default();

        gamepads.feed(&mut raw_input);

        let keys: Vec<(Key, bool)> = raw_input
            .events
            .iter()
            .filter_map(|event| match event {
                Event::Key { key, pressed, .. } => Some((*key, *pressed)),
                _ => None,
            })
            .collect();
        assert_eq!(keys, [(Key::ArrowDown, true), (Key::ArrowDown, false)]);
        gamepads.feed(&mut raw_input);
        assert_eq!(raw_input.events.len(), 2, "each press is fed once");
    }
}
