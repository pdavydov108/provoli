//! Shared harness for the UI integration tests: boot the real app
//! headlessly with a fixture PDF, isolated from the user's recents
//! store (which starts empty for every test), and drive its view
//! through iced's test simulator.

use std::ffi::OsString;
use std::path::{Path, PathBuf};
use std::sync::{Mutex, MutexGuard, OnceLock};

use iced::futures::StreamExt;
use iced_test::{Simulator, runtime, selector::Target, simulator};

use provoli::app::{self, Message};
use provoli::ui::{App, Pane};

/// The fixtures directory, resolved at compile time. Integration tests
/// are not compiled under `cfg(test)`, so the core's test-only helper
/// is out of reach.
pub fn fixtures_dir() -> &'static Path {
    Path::new(concat!(env!("CARGO_MANIFEST_DIR"), "/tests/fixtures"))
}

/// The temp HOME every test's boot records its recents into. One per
/// process: `HOME` is process-wide and the tests run on parallel
/// threads, so each test also holds `HOME_LOCK` for its whole run.
static TEMP_HOME: OnceLock<PathBuf> = OnceLock::new();
static HOME_LOCK: Mutex<()> = Mutex::new(());

fn temp_home() -> &'static Path {
    TEMP_HOME.get_or_init(|| {
        std::env::temp_dir().join(format!("provoli-ui-test-home-{}", std::process::id()))
    })
}

/// The recents store the app writes: the production default file, which
/// `HomeGuard` points at the temp HOME. Only call it with a live guard —
/// the test binary links the production lib (not compiled under
/// `cfg(test)`), so the app's store is this file under `$HOME`.
pub fn recents_file() -> PathBuf {
    provoli::core::recents::default_file()
}

/// The user-bookmarks store the app writes (task 070): the production
/// default file, which `HomeGuard` points at the temp HOME. Only call
/// it with a live guard — as with `recents_file`, the app's store is
/// this file under `$HOME`.
pub fn bookmarks_file() -> PathBuf {
    provoli::core::user_bookmarks::default_file()
}

/// Points `HOME` at the temp dir for the guard's life, so a test's boot
/// and opens never touch the user's real recents store. Dropping it
/// restores the previous value.
pub struct HomeGuard {
    _lock: MutexGuard<'static, ()>,
    previous_home: Option<OsString>,
}

impl HomeGuard {
    pub fn new() -> Self {
        // Recover from poison: a sibling test panicking while holding
        // the lock must not take this test down with it.
        let lock = HOME_LOCK
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        let previous_home = std::env::var_os("HOME");
        std::fs::create_dir_all(temp_home().join(".config/provoli")).expect("temp HOME config dir");
        // `set_var` is unsafe in edition 2024: we hold `HOME_LOCK`, so
        // no other test thread reads or writes the environment in the
        // meantime.
        unsafe {
            std::env::set_var("HOME", temp_home());
        }
        Self {
            _lock: lock,
            previous_home,
        }
    }
}

impl Drop for HomeGuard {
    fn drop(&mut self) {
        if let Some(home) = self.previous_home.take() {
            unsafe { std::env::set_var("HOME", home) }
        } else {
            unsafe { std::env::remove_var("HOME") }
        }
    }
}

/// The app booted headlessly with a fixture, as if it were the
/// command-line argument, still holding its boot task and the recents
/// guard.
pub struct Harness {
    pub app: App,
    /// The boot task: the renders the boot request names (the document's
    /// top in both panes, task 056), one message each, in completion
    /// order.
    pub boot_task: iced::Task<Message>,
    _home: HomeGuard,
}

impl Harness {
    /// Boot the app with `fixture` (from `tests/fixtures`), under the
    /// temp HOME.
    pub fn boot(fixture: &str) -> Self {
        let home = HomeGuard::new();
        // Every test boots with an empty recents list and no user
        // bookmarks. The guard's lock serializes the tests, so nothing
        // records between this clear and the boot's own record.
        let _ = std::fs::remove_file(recents_file());
        let _ = std::fs::remove_file(bookmarks_file());
        let (app, boot_task) = app::boot_with(&fixtures_dir().join(fixture));
        Self {
            app,
            boot_task,
            _home: home,
        }
    }
}

/// A headless simulator over the app's current view, at the default
/// 1024x768.
pub fn view_simulator(app: &App) -> Simulator<'_, Message> {
    simulator(app::view(app))
}

/// The scrollable the `pane` id names, in `sim`.
pub fn pane_scrollable(sim: &mut Simulator<'_, Message>, pane: Pane) -> Target {
    let target = sim.find(pane.id()).expect("the pane's scrollable");
    match target {
        Target::Scrollable { .. } => target,
        other => panic!("the pane's target is not a scrollable: {other:?}"),
    }
}

/// The content geometry of `pane`'s scrollable in `sim`: the content's
/// bounds (the full page column, scrolled or not) and the current scroll
/// translation.
pub fn pane_content(
    sim: &mut Simulator<'_, Message>,
    pane: Pane,
) -> (iced::Rectangle, iced::Vector) {
    let target = pane_scrollable(sim, pane);
    match target {
        Target::Scrollable {
            content_bounds,
            translation,
            ..
        } => (content_bounds, translation),
        // `pane_scrollable` selects the pane's scrollable.
        _ => unreachable!(),
    }
}

/// Wheel `pixels` over `pane`'s center (positive scrolls down) and
/// return the messages the view produced. The scrollable only honors a
/// wheel with the cursor over it, so the cursor is pointed at the
/// pane's center first. Consumes the simulator: its scrollable state is
/// the simulation, and the messages are the point.
pub fn wheel(sim: Simulator<'_, Message>, pane: Pane, pixels: f32) -> Vec<Message> {
    let mut sim = sim;
    let target = pane_scrollable(&mut sim, pane);
    let Target::Scrollable { bounds, .. } = target else {
        // `pane_scrollable` selects the pane's scrollable.
        unreachable!()
    };
    sim.point_at(bounds.center());
    sim.simulate([iced::Event::Mouse(iced::mouse::Event::WheelScrolled {
        delta: iced::mouse::ScrollDelta::Pixels { x: 0.0, y: -pixels },
    })]);
    sim.into_messages().collect()
}

/// Ctrl+wheel `zoom` over `pane`'s center (positive zooms in) and
/// return the messages the view produced. The Ctrl state is set in the
/// same simulation as the wheel, so the wrapper sees the held key: the
/// wheel is consumed as a zoom (task 059), never a scroll. Consumes the
/// simulator, as `wheel` does.
pub fn ctrl_wheel(sim: Simulator<'_, Message>, pane: Pane, zoom: f32) -> Vec<Message> {
    let mut sim = sim;
    let target = pane_scrollable(&mut sim, pane);
    let Target::Scrollable { bounds, .. } = target else {
        // `pane_scrollable` selects the pane's scrollable.
        unreachable!()
    };
    sim.point_at(bounds.center());
    sim.simulate([
        iced::Event::Keyboard(iced::keyboard::Event::ModifiersChanged(
            iced::keyboard::Modifiers::CTRL,
        )),
        iced::Event::Mouse(iced::mouse::Event::WheelScrolled {
            delta: iced::mouse::ScrollDelta::Pixels { x: 0.0, y: zoom },
        }),
    ]);
    sim.into_messages().collect()
}

/// Wheel `pixels` over `pane`'s center and return the report's
/// `(offset, viewport_height)`: the wheel event reaches the real view,
/// which reports its new offset as a single `Scrolled` naming `pane`.
pub fn wheel_scrolled(app: &App, pane: Pane, pixels: f32) -> (f32, f32) {
    let messages = wheel(view_simulator(app), pane, pixels);
    let [
        Message::Scrolled {
            pane: reported,
            offset,
            viewport_height,
        },
    ] = messages.as_slice()
    else {
        panic!(
            "the wheel produced exactly one scroll report, got {} message(s)",
            messages.len()
        )
    };
    assert_eq!(*reported, pane, "the report names the wheeled pane");
    (*offset, *viewport_height)
}

/// Drain a task's messages and feed each to the real `update`, in
/// order, as iced's event loop would; return them (one per rendered
/// page or thumbnail, in completion order). Consumes the task.
pub fn feed_task(app: &mut App, task: iced::Task<Message>) -> Vec<Message> {
    let rendered = task_messages(task);
    for message in &rendered {
        // `update` takes the message by value; the clone lets the vector
        // be returned as well.
        let _task = app::update(app, message.clone());
    }
    rendered
}

/// The messages a task produces, in order. Widget-operation actions
/// (the panes' scroll commands) carry no message: they act on the UI
/// directly.
pub fn task_messages(task: iced::Task<Message>) -> Vec<Message> {
    let Some(stream) = runtime::task::into_stream(task) else {
        return Vec::new();
    };
    iced::futures::executor::block_on(async {
        stream
            .filter_map(|action| async {
                match action {
                    runtime::Action::Output(message) => Some(message),
                    _ => None,
                }
            })
            .collect()
            .await
    })
}
