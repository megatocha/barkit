//! What else is on the taskbar and how much room is left for the widget.
//!
//! Regular window coordinates lie here: XAML draws the buttons, and the old `ReBarWindow32` doesn't
//! follow them. UI Automation knows the real edges, but it takes tens of milliseconds to answer,
//! so we ask it in a separate thread and only when somebody's window has appeared or closed.

use crate::shell::Taskbar;
use std::sync::mpsc::{Receiver, Sender, channel};
use windows::Win32::Foundation::{HANDLE, HWND, LPARAM, RECT, WPARAM};
use windows::Win32::System::Com::*;
use windows::Win32::UI::Accessibility::*;
use windows::Win32::UI::WindowsAndMessaging::*;
use windows::core::{PCWSTR, Result, w};

const XAML: PCWSTR = w!("Windows.UI.Composition.DesktopWindowContentBridge");

/// A button on the taskbar: its start and end along the bar in pixels from the edge.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Button {
    pub start: i32,
    pub end: i32,
    /// A button of an open or pinned app, not the weather widgets and not the search.
    pub app: bool,
}

#[derive(Clone, Copy)]
struct Ask {
    taskbar: isize,
    origin: i32,
    vertical: bool,
}

/// What stands on one of the taskbars.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Answer {
    /// The window of the taskbar the question was about.
    pub taskbar: isize,
    pub buttons: Vec<Button>,
    /// Where the clock and the icons next to it begin.
    pub clock: Option<i32>,
}

pub struct Neighbors {
    ask: Sender<Ask>,
    answers: Receiver<Answer>,
}

impl Neighbors {
    /// `notify` is called from the thread when the answer is ready.
    pub fn new(notify: impl Fn() + Send + 'static) -> Self {
        let (ask, asked) = channel();
        let (answer, answers) = channel();
        let thread = std::thread::Builder::new().name("taskbar".into()).stack_size(512 * 1024);
        let _ = thread.spawn(move || serve(asked, answer, notify));
        Self { ask, answers }
    }

    pub fn ask(&self, bar: &Taskbar) {
        let ask = Ask { taskbar: bar.window.0 as isize, origin: bar.origin(), vertical: bar.vertical() };
        let _ = self.ask.send(ask);
    }

    /// The answers that have come since the last time, the newest one for a taskbar is the last.
    pub fn answers(&self) -> impl Iterator<Item = Answer> {
        self.answers.try_iter()
    }
}

fn serve(asked: Receiver<Ask>, answer: Sender<Answer>, notify: impl Fn()) {
    unsafe {
        if CoInitializeEx(None, COINIT_MULTITHREADED).is_err() {
            return;
        }
        let Ok(automation) = CoCreateInstance::<_, IUIAutomation>(&CUIAutomation, None, CLSCTX_INPROC_SERVER) else {
            return;
        };
        while let Ok(first) = asked.recv() {
            // Only the last question about every taskbar needs an answer.
            let mut asks = vec![first];
            for ask in asked.try_iter() {
                asks.retain(|a| a.taskbar != ask.taskbar);
                asks.push(ask);
            }
            for ask in asks {
                if let Ok(found) = look(&automation, ask) {
                    if answer.send(found).is_err() {
                        return;
                    }
                    notify();
                }
            }
        }
    }
}

/// The buttons live in a window of their own, and asking only that one is four times cheaper for us and for
/// explorer. If it is not there or has no apps, the whole taskbar gets asked.
fn look(automation: &IUIAutomation, ask: Ask) -> Result<Answer> {
    let taskbar = HWND(ask.taskbar as _);
    let inner = unsafe { FindWindowExW(Some(taskbar), None, XAML, None) };
    if let Ok(answer) = inner.and_then(|window| measure(automation, window, ask))
        && answer.buttons.iter().any(|b| b.app)
    {
        return Ok(answer);
    }
    measure(automation, taskbar, ask)
}

fn measure(automation: &IUIAutomation, window: HWND, ask: Ask) -> Result<Answer> {
    unsafe {
        // Everything comes in one answer, without a request per button.
        let cache = automation.CreateCacheRequest()?;
        cache.AddProperty(UIA_ClassNamePropertyId)?;
        cache.AddProperty(UIA_ControlTypePropertyId)?;
        cache.AddProperty(UIA_BoundingRectanglePropertyId)?;
        cache.SetAutomationElementMode(AutomationElementMode_None)?;
        let root = automation.ElementFromHandle(window)?;
        let all = root.FindAllBuildCache(TreeScope_Descendants, &automation.CreateTrueCondition()?, &cache)?;
        let (mut buttons, mut clock) = (Vec::new(), None);
        for i in 0..all.Length()? {
            let item = all.GetElement(i)?;
            let class = String::from_utf16_lossy(&item.CachedClassName()?);
            if item.CachedControlType()? != UIA_ButtonControlTypeId {
                continue;
            }
            let r = item.CachedBoundingRectangle()?;
            let (start, end) = if ask.vertical { (r.top, r.bottom) } else { (r.left, r.right) };
            let (start, end) = (start - ask.origin, end - ask.origin);
            if end <= start {
                continue;
            }
            if class.starts_with("SystemTray.") {
                clock = Some(clock.map_or(start, |c: i32| c.min(start)));
            } else {
                buttons.push(Button { start, end, app: class.starts_with("Taskbar.TaskListButton") });
            }
        }
        buttons.sort_by_key(|b| b.start);
        Ok(Answer { taskbar: ask.taskbar, buttons, clock })
    }
}

// ---------------------------------------------------------------- widgets of other programs

/// The property of a widget with its rank. It is a promise too: whoever has it steps aside for those who come
/// earlier. BudsBar up to 0.6.2 has only `barkit.rank` and never moves, so it counts as a stranger.
const RANK: PCWSTR = w!("barkit.order");

/// The place of a widget in the row. The first one takes the best spot, the others go around it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Rank {
    pub order: u32,
    /// The row begins at the far end of the taskbar and not by the clock.
    pub corner: bool,
}

impl Rank {
    /// Never zero: that is what a window without the property has.
    fn pack(self) -> usize {
        (self.order as usize) << 2 | (self.corner as usize) << 1 | 1
    }

    fn unpack(value: usize) -> Option<Self> {
        (value & 1 == 1).then_some(Self { order: (value >> 2) as u32, corner: value & 2 != 0 })
    }
}

/// A window that another program has put on the taskbar.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Guest {
    pub window: isize,
    pub process: u32,
    pub thread: u32,
    pub start: i32,
    pub end: i32,
    /// None for a stranger: it knows nothing about others and won't move itself.
    pub rank: Option<Rank>,
}

impl Guest {
    /// Two widgets that both step aside would run from each other forever, so only the later one does.
    /// The same number twice happens when one of them has lost its settings.
    pub fn earlier(&self, order: u32, window: HWND) -> bool {
        self.rank.is_none_or(|rank| (rank.order, self.window) < (order, window.0 as isize))
    }
}

/// The message that widgets send each other when one has appeared, moved or gone, or when the ranks have changed.
/// The rank of the receiver may be among them, see `swap`.
pub fn moved_message() -> u32 {
    unsafe { RegisterWindowMessageW(w!("barkit.moved")) }
}

pub fn set_rank(widget: HWND, rank: Rank) {
    let _ = unsafe { SetPropW(widget, RANK, Some(HANDLE(rank.pack() as _))) };
}

pub fn rank(widget: HWND) -> Option<Rank> {
    Rank::unpack(unsafe { GetPropW(widget, RANK) }.0 as usize)
}

/// All widgets of other programs that are seen on the taskbar.
pub fn guests(bar: &Taskbar) -> Vec<Guest> {
    let mut found = Vec::new();
    for window in foreign(bar) {
        let (mut process, mut r) = (0, RECT::default());
        unsafe {
            let thread = GetWindowThreadProcessId(window, Some(&mut process));
            if !IsWindowVisible(window).as_bool() || GetWindowRect(window, &mut r).is_err() {
                continue;
            }
            let (start, end) = if bar.vertical() { (r.top, r.bottom) } else { (r.left, r.right) };
            let (start, end) = (start - bar.origin(), end - bar.origin());
            if end > start {
                found.push(Guest { window: window.0 as isize, process, thread, start, end, rank: rank(window) });
            }
        }
    }
    found
}

/// Who stands next to this widget and can change places with it: on the left or above, on the right or below.
pub fn sides(widget: HWND, guests: &[Guest]) -> [Option<Guest>; 2] {
    let Some(Rank { order, corner }) = rank(widget) else { return [None; 2] };
    beside(order, corner, widget, guests)
}

fn beside(order: u32, corner: bool, widget: HWND, guests: &[Guest]) -> [Option<Guest>; 2] {
    let row = || guests.iter().copied().filter(|g| g.rank.is_some_and(|r| r.corner == corner));
    let place = |g: &Guest| (g.rank.map(|r| r.order), g.window);
    let before = row().filter(|g| g.earlier(order, widget)).max_by_key(place);
    let after = row().filter(|g| !g.earlier(order, widget)).min_by_key(place);
    // By the clock the row grows to the left.
    if corner { [before, after] } else { [after, before] }
}

/// Which sides have somebody to change places with.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Moves {
    /// On the left or above, on the right or below.
    pub sides: [bool; 2],
    pub vertical: bool,
}

/// None when the widget stands alone.
pub fn moves(bar: &Taskbar, widget: HWND, guests: &[Guest]) -> Option<Moves> {
    let sides = sides(widget, guests).map(|guest| guest.is_some());
    sides.contains(&true).then_some(Moves { sides, vertical: bar.vertical() })
}

/// Changes places with a neighbor. Both find their new ranks on their windows once `tell_guests` is called.
pub fn swap(widget: HWND, with: &Guest) {
    let (Some(mine), Some(theirs)) = (rank(widget), with.rank) else { return };
    let (my, their) = swapped(mine.order, theirs.order, with.earlier(mine.order, widget));
    set_rank(widget, Rank { order: my, ..mine });
    set_rank(HWND(with.window as _), Rank { order: their, ..theirs });
}

/// `behind` is whether the first one was the later one.
fn swapped(mine: u32, theirs: u32, behind: bool) -> (u32, u32) {
    match (mine == theirs, behind) {
        (false, _) => (theirs, mine),
        (true, true) => (mine, theirs + 1),
        (true, false) => (mine + 1, theirs),
    }
}

/// Tells without polling that the clock area or the widget of another program has moved, hidden or gone away.
pub struct Watch(Vec<HWINEVENTHOOK>);

impl Watch {
    pub fn new(bar: &Taskbar, guests: &[Guest], notify: WINEVENTPROC) -> Self {
        let mut explorer = 0;
        let thread = unsafe { GetWindowThreadProcessId(bar.tray, Some(&mut explorer)) };
        let to = EVENT_OBJECT_LOCATIONCHANGE;
        let hook = |process, thread, from| unsafe {
            SetWinEventHook(from, to, None, notify, process, thread, WINEVENT_OUTOFCONTEXT)
        };
        let clock = hook(explorer, thread, to);
        let guests = guests.iter().map(|g| hook(g.process, g.thread, EVENT_OBJECT_DESTROY));
        Self([clock].into_iter().chain(guests).filter(|hook| !hook.is_invalid()).collect())
    }
}

impl Drop for Watch {
    fn drop(&mut self) {
        for hook in self.0.drain(..) {
            let _ = unsafe { UnhookWinEvent(hook) };
        }
    }
}

/// Tells the other widgets on the taskbar to look around again.
pub fn tell_guests(bar: &Taskbar) {
    for window in foreign(bar) {
        let _ = unsafe { PostMessageW(Some(window), moved_message(), WPARAM(0), LPARAM(0)) };
    }
}

/// Children of the taskbar that belong neither to explorer nor to this program.
fn foreign(bar: &Taskbar) -> Vec<HWND> {
    let (mut all, mut last, mut explorer) = (Vec::new(), None, 0);
    unsafe { GetWindowThreadProcessId(bar.window, Some(&mut explorer)) };
    let own = std::process::id();
    while let Ok(window) = unsafe { FindWindowExW(Some(bar.window), last, None, None) } {
        let mut process = 0;
        unsafe { GetWindowThreadProcessId(window, Some(&mut process)) };
        if process != explorer && process != own {
            all.push(window);
        }
        last = Some(window);
    }
    all
}

/// Puts the widgets of others among the buttons. One that stands right after the apps counts as an app:
/// `spare` is the gap it leaves for one more button.
pub fn among(buttons: &[Button], guests: &[Guest], spare: i32) -> Vec<Button> {
    let mut all = buttons.to_vec();
    let mut guests = guests.to_vec();
    guests.sort_by_key(|g| g.start);
    for guest in guests {
        let last = all.iter().filter(|b| b.app).map(|b| b.end).max();
        let app = last.is_some_and(|last| (last..=last + spare).contains(&guest.start));
        all.push(Button { start: guest.start, end: guest.end, app });
    }
    all.sort_by_key(|b| b.start);
    all
}

// ---------------------------------------------------------------- the place

/// Looks for a place for the widget between the last app button and the clock. `lengths` go from the full
/// look to the shortest. Returns the number of the look and the coordinate where the widget ends.
pub fn slot(buttons: &[Button], tray_at: i32, lengths: &[i32], margin: i32) -> (usize, i32) {
    let apps_end = buttons.iter().filter(|b| b.app).map(|b| b.end).max().unwrap_or(0);
    // The weather button may stand between the apps and the clock: go around it.
    let between = buttons.iter().filter(|b| b.start >= apps_end && b.start < tray_at);
    for (fit, length) in lengths.iter().enumerate() {
        let mut end = tray_at;
        for button in between.clone().rev() {
            if end - button.end >= length + margin {
                return (fit, end);
            }
            end = button.start;
        }
        if end - apps_end >= length + margin {
            return (fit, end);
        }
    }
    (lengths.len() - 1, tray_at)
}

/// The same for the other end of the taskbar. When the apps stand in the middle, it is the corner or the room
/// after the weather. When they begin at the edge, it is right after them, with `spare` left for one more
/// button: otherwise a new window would show up under the widget.
pub fn far_slot(buttons: &[Button], tray_at: i32, lengths: &[i32], margin: i32, spare: i32) -> (usize, i32) {
    let apps = || buttons.iter().filter(|b| b.app);
    let (Some(first), Some(last)) = (apps().map(|b| b.start).min(), apps().map(|b| b.end).max()) else {
        return slot(buttons, tray_at, lengths, margin);
    };
    for (fit, length) in lengths.iter().enumerate() {
        let mut from = 0;
        for button in buttons.iter().filter(|b| b.start <= first) {
            if button.start - from >= length + 2 * margin {
                return (fit, from + margin + length);
            }
            from = from.max(button.end);
        }
    }
    let from = last + spare;
    let until = buttons.iter().map(|b| b.start).filter(|start| *start >= last).fold(tray_at, i32::min);
    let by_clock = slot(buttons, tray_at, lengths, margin);
    // When there is little room, both ends are the same place, and the one that shows more wins.
    match lengths.iter().position(|length| until - from >= length + margin) {
        Some(fit) if until < tray_at || fit <= by_clock.0 => (fit, from + lengths[fit]),
        _ => by_clock,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn button(start: i32, end: i32, app: bool) -> Button {
        Button { start, end, app }
    }

    const SIZES: [i32; 3] = [100, 70, 38];

    #[test]
    fn shrinks_when_apps_come_close() {
        let at = |end| slot(&[button(0, 55, false), button(55, end, true)], 1583, &SIZES, 4);
        assert_eq!(at(495), (0, 1583));
        assert_eq!(at(1490), (1, 1583));
        assert_eq!(at(1520), (2, 1583));
        assert_eq!(at(1583), (2, 1583), "no room at all: only the icon stays by the clock");
    }

    #[test]
    fn steps_over_weather() {
        let weather = button(1430, 1583, false);
        assert_eq!(slot(&[button(55, 495, true), weather], 1583, &SIZES, 4), (0, 1430));
        // It is tight to the left of the weather, but there is a gap between it and the clock.
        let weather = button(1340, 1500, false);
        assert_eq!(slot(&[button(55, 1300, true), weather], 1583, &SIZES, 4), (1, 1583));
    }

    #[test]
    fn far_end_is_the_corner_or_right_after_the_apps() {
        let at = |buttons: &[Button]| far_slot(buttons, 1583, &SIZES, 4, 44);
        // The apps are in the middle.
        let middle = |start| [button(start, start + 55, false), button(start + 55, 1100, true)];
        assert_eq!(at(&middle(600)), (0, 104));
        assert_eq!(at(&middle(90)), (1, 74));
        // The weather is in the corner already.
        let [start, app] = middle(600);
        assert_eq!(at(&[button(0, 180, false), start, app]), (0, 284));
        // The apps begin at the edge.
        assert_eq!(at(&[button(0, 55, false), button(55, 495, true)]), (0, 639));
        assert_eq!(at(&[button(0, 55, false), button(55, 495, true), button(620, 700, false)]), (1, 609));
        assert_eq!(at(&[button(0, 55, false), button(55, 1470, true)]), (0, 1583), "more fits by the clock");
        assert_eq!(at(&[]), (0, 1583));
    }

    fn guest(start: i32, end: i32) -> Guest {
        Guest { window: 1, process: 1, thread: 1, start, end, rank: None }
    }

    fn ranked(window: isize, order: u32, corner: bool) -> Guest {
        Guest { window, rank: Some(Rank { order, corner }), ..guest(0, 100) }
    }

    #[test]
    fn ranks_survive_the_property() {
        for rank in
            [Rank { order: 0, corner: false }, Rank { order: 0, corner: true }, Rank { order: 20, corner: false }]
        {
            assert_eq!(Rank::unpack(rank.pack()), Some(rank));
        }
        assert_eq!(Rank::unpack(0), None);
    }

    #[test]
    fn only_the_later_one_steps_aside() {
        let me = HWND(5 as _);
        assert!(ranked(9, 10, false).earlier(20, me) && !ranked(9, 20, false).earlier(10, me));
        // With equal numbers exactly one of the two gives way.
        assert!(!ranked(9, 10, false).earlier(10, me) && ranked(5, 10, false).earlier(10, HWND(9 as _)));
        assert!(guest(0, 100).earlier(0, me), "a stranger never moves");
    }

    #[test]
    fn neighbors_stand_on_both_sides() {
        let me = HWND(5 as _);
        let all = [ranked(1, 30, false), ranked(2, 10, false), ranked(3, 40, false), ranked(4, 20, true), guest(0, 9)];
        let windows = |order, corner| beside(order, corner, me, &all).map(|g| g.map(|g| g.window));
        // By the clock the first one is the rightmost, at the other end the leftmost.
        assert_eq!(windows(20, false), [Some(1), Some(2)]);
        assert_eq!(windows(5, false), [Some(2), None]);
        assert_eq!(windows(50, false), [None, Some(3)]);
        assert_eq!(windows(30, true), [Some(4), None]);
        assert_eq!(beside(20, true, me, &[guest(0, 9)]), [None, None], "a stranger can't be asked to move");
    }

    #[test]
    fn swapping_turns_the_order_around() {
        assert_eq!([swapped(20, 10, true), swapped(10, 20, false)], [(10, 20), (20, 10)]);
        assert_eq!([swapped(10, 10, true), swapped(10, 10, false)], [(10, 11), (11, 10)]);
    }

    #[test]
    fn steps_aside_for_widgets_of_others() {
        let apps = [button(0, 55, false), button(55, 495, true)];
        // By the clock.
        let all = among(&apps, &[guest(1473, 1583)], 44);
        assert_eq!(slot(&all, 1583, &SIZES, 4), (0, 1473));
        // Right after the apps, where the other one stands too.
        let all = among(&apps, &[guest(539, 649)], 44);
        assert_eq!(far_slot(&all, 1583, &SIZES, 4, 44), (0, 649 + 44 + 100));
        // In the free corner, when the apps are in the middle.
        let middle = [button(600, 655, false), button(655, 1100, true)];
        assert_eq!(far_slot(&among(&middle, &[guest(4, 114)], 44), 1583, &SIZES, 4, 44), (0, 114 + 4 + 100));
    }

    #[test]
    fn knows_nothing_yet() {
        assert_eq!(slot(&[], 1583, &SIZES, 4), (0, 1583));
    }

    /// Asks the real taskbar: `cargo test --lib live -- --ignored --nocapture`.
    #[test]
    #[ignore = "needs a desktop"]
    fn live() {
        let bar = Taskbar::find().unwrap();
        let ask = Ask { taskbar: bar.window.0 as isize, origin: bar.origin(), vertical: bar.vertical() };
        let automation: IUIAutomation = unsafe {
            CoInitializeEx(None, COINIT_MULTITHREADED).unwrap();
            CoCreateInstance(&CUIAutomation, None, CLSCTX_INPROC_SERVER).unwrap()
        };
        let answer = look(&automation, ask).unwrap();
        println!("{:?}, clock from {}\n{answer:?}\n{:?}", bar.edge, bar.tray_at, guests(&bar));
        assert!(answer.buttons.iter().any(|b| b.app));
        let whole = measure(&automation, bar.window, ask).unwrap();
        assert_eq!(answer.buttons, whole.buttons, "the short way sees the same");
    }
}
