//! The two threads that follow the open windows and the mouse.
use super::*;

/// Follows the open windows, the screens and the taskbars Explorer might bring back.
// ponytail: polls every 300 ms; event hooks if the delay or the cost matters
pub fn watch_windows(app: AppHandle) {
    apps::com();
    let (mut peeked, mut off) = (false, 15);
    let (mut checked, mut suspect) = (Instant::now(), vec![]);
    // Apart: sound or network may answer slowly, and the dock must not wait.
    let h = app.clone();
    std::thread::spawn(move || {
        apps::com();
        loop {
            let needs = { let d = h.state::<Docks>(); let s = d.get(); (shell::is_active() && !s.unseen()).then(|| s.needs()) };
            if let Some(needs) = needs { let now = status::read(needs); h.state::<Docks>().get().status = now }
            std::thread::sleep(Duration::from_millis(1500));
        }
    });
    let h = app.clone();
    std::thread::spawn(move || {
        apps::com_apart();
        loop {
            if shell::is_active() && !h.state::<Docks>().get().unseen() { read_folders(&h) }
            std::thread::sleep(Duration::from_millis(500));
        }
    });
    loop {
        std::thread::sleep(Duration::from_millis(300));
        let mut again = glass::SCREENS_CHANGED.swap(false, Ordering::Relaxed);
        if shell::is_active() {
            let docks = app.state::<Docks>();
            // End of the Windows taskbar preview: the dock takes its place back.
            let peek = shell::peeking().is_some();
            if peeked && !peek { let h = app.clone(); let _ = app.run_on_main_thread(move || show(&h)); }
            peeked = peek;
            // Taskbars are back: Explorer may have restarted and forgotten the reserved space.
            if shell::rehide() { docks.get().reserved.clear(); again = true }
            // Windows shifts windows when the work area changes: put the dock back in place.
            again |= docks.get().spots.values().any(|&(h, x, y)| apps::corner(h).is_some_and(|c| c != (x, y)));
            // Missing twice, two seconds apart: not just Windows still busy with a new request.
            if checked.elapsed() >= Duration::from_secs(2) {
                checked = Instant::now();
                let now = room_lost(&docks.get());
                let lost: Vec<String> = now.iter().filter(|l| suspect.contains(*l)).cloned().collect();
                suspect = now;
                if !lost.is_empty() {
                    suspect.clear();
                    let h = app.clone();
                    let _ = app.run_on_main_thread(move || reserve_again(&h, lost));
                }
            }
        }
        if again {
            let h = app.clone();
            let _ = app.run_on_main_thread(move || apply(&h));
        }
        // The five seconds after going back to Windows.
        if !shell::is_active() { if off < 15 { off += 1; shell::reshow() } continue }
        off = 0;
        refresh(&app);
    }
}

/// Outside the dock, the transparent window lets clicks through. Also watches for the mouse nearing
/// the edge of a hidden dock, without intercepting anything.
// ponytail: polls, fast only while the mouse moves; a global hook would add its delay to every input, games included
pub fn watch_mouse(app: AppHandle) {
    let (mut over, mut close): (HashMap<String, bool>, HashMap<String, bool>) = Default::default();
    let (mut last, mut moved_at, mut unseen) = ((0, 0, false), Instant::now(), false);
    let mut drag = desktop::Drag::default();
    loop {
        // A still mouse is looked at less often: its first move is seen 50 ms late at worst.
        let wait = if !shell::is_active() || unseen { 100 } else if moved_at.elapsed() < Duration::from_secs(1) { 15 } else { 50 };
        std::thread::sleep(Duration::from_millis(wait));
        if !shell::is_active() { continue }
        let mut p = POINT { x: 0, y: 0 };
        if unsafe { GetCursorPos(&mut p) } == 0 { continue }
        // A slider or an icon being dragged keeps the mouse, even outside.
        let held = unsafe { GetAsyncKeyState(VK_LBUTTON as i32) } < 0;
        if (p.x, p.y, held) != last { (last, moved_at) = ((p.x, p.y, held), Instant::now()) }
        drag.follow(p.x, p.y, held);
        let within = |r: &Rect| p.x >= r.0 && p.x < r.0 + r.2 && p.y >= r.1 && p.y < r.1 + r.3;
        let now: Vec<(String, bool, Option<bool>)> = {
            let docks = app.state::<Docks>();
            let s = docks.get();
            unseen = s.unseen();
            s.hit.iter().map(|(k, zones)| {
                let inside = zones.iter().any(within);
                // The dock and the groups beside it come and go together.
                let both = || s.screens.iter().filter(|x| x.label == *k || x.bar == *k).flat_map(|x| [&x.label, &x.bar]).filter_map(|l| s.hit.get(l)).flatten().any(within);
                (k.clone(), inside, s.edges.get(k).map(|e| within(e) || both()))
            }).collect()
        };
        for (label, inside, near) in now {
            let inside = inside || held && over.get(&label) == Some(&true);
            let (moved, came) = (over.insert(label.clone(), inside) != Some(inside), near.is_some() && close.insert(label.clone(), near == Some(true)) != near);
            if !moved && !came { continue }
            let Some(win) = app.get_webview_window(&label) else { continue };
            if came { let _ = win.eval(format!("window.reach && reach({})", near == Some(true))); }
            if moved {
                let _ = win.set_ignore_cursor_events(!inside);
                if !inside { let _ = win.eval("window.leave && leave()"); }
            }
        }
    }
}
