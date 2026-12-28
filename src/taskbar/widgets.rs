//! The dock's widgets: processor and memory, the next prayer and the timer.
//! All off at first; a timer runs only while one of them is on.

use windows::Win32::System::SystemInformation::GetLocalTime;
use windows::Win32::UI::WindowsAndMessaging::{KillTimer, SetTimer};

use crate::prayer::panel::upcoming;
use crate::prayer::Times;
use crate::taskmgr::sys::{memory, system_cpu, system_times};
use crate::widgets::timer::{self, left_text, now_ms};

use super::{Host, TIMER_WIDGETS};

/// How often the readings are taken; the timer's seconds need one each.
const SLOW_MS: u32 = 2000;
const FAST_MS: u32 = 1000;
/// The prayer times' file is read again after this long.
const TIMES_MS: u64 = 60_000;

/// The two lines of each widget; `None` shows nothing and takes no room.
#[derive(Clone, PartialEq, Eq, Debug, Default)]
pub struct Widgets {
    pub cpu: Option<(String, String)>,
    pub prayer: Option<(String, String)>,
    pub timer: Option<(String, String)>,
}

#[derive(Default)]
pub struct Readings {
    cpu_times: Option<(u64, u64)>,
    times: Option<(u64, Option<Times>)>,
    pub shown: Widgets,
}

fn cpu_lines(cpu: f32, used: u64, total: u64) -> (String, String) {
    let ram = if total == 0 { 0 } else { used.saturating_mul(100) / total };
    (format!("CPU {cpu:.0}%"), format!("RAM {ram}%"))
}

/// "1:20" until the prayer, a started minute counting whole.
fn until(seconds: u32) -> String {
    let m = seconds.div_ceil(60);
    format!("{}:{:02}", m / 60, m % 60)
}

impl Host {
    /// Starts or stops the readings, as the settings say.
    pub(super) fn arm_widgets(&mut self) {
        let want = self.cfg.cpu || self.cfg.prayer || self.cfg.timer;
        if let Some(b) = self.bars.first() {
            unsafe {
                if want {
                    SetTimer(Some(b.hwnd), TIMER_WIDGETS, if self.cfg.timer { FAST_MS } else { SLOW_MS }, None);
                } else {
                    let _ = KillTimer(Some(b.hwnd), TIMER_WIDGETS);
                }
            }
        }
        self.readings = Readings::default();
        if want {
            self.read_widgets();
        }
    }

    pub(super) fn on_widgets_timer(&mut self) {
        if self.read_widgets() {
            self.redraw_all();
        }
    }

    /// Reads what the widgets show; true when their words changed.
    fn read_widgets(&mut self) -> bool {
        let mut now = Widgets::default();
        let r = &mut self.readings;
        if self.cfg.cpu {
            let cur = system_times();
            let cpu = r.cpu_times.zip(cur).map_or(0.0, |(a, b)| system_cpu(a, b));
            r.cpu_times = cur;
            let (used, total) = memory();
            let (mut a, mut b) = cpu_lines(cpu, used, total);
            // A side dock is narrow: the numbers alone, the tip says what.
            if self.side.is_vertical() {
                (a, b) = (a.replace("CPU ", ""), b.replace("RAM ", ""));
            }
            now.cpu = Some((a, b));
        }
        if self.cfg.prayer {
            let tick = now_ms();
            if r.times.is_none_or(|(at, _)| tick.saturating_sub(at) >= TIMES_MS) {
                r.times = Some((tick, crate::prayer::saved_times()));
            }
            now.prayer = r.times.and_then(|(_, t)| t).map(|t| {
                let c = unsafe { GetLocalTime() };
                let s = u32::from(c.wHour) * 3600 + u32::from(c.wMinute) * 60 + u32::from(c.wSecond);
                let (name, left) = upcoming(&t, s);
                (name.to_string(), until(left))
            });
        }
        if self.cfg.timer {
            now.timer = timer::shown().left(now_ms()).map(|l| ("\u{23F1}".to_string(), left_text(l)));
        }
        let changed = now != r.shown;
        r.shown = now;
        changed
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_widgets_say_their_readings_in_two_short_lines() {
        assert_eq!(cpu_lines(12.4, 1, 2), ("CPU 12%".into(), "RAM 50%".into()));
        assert_eq!(cpu_lines(0.0, 0, 0).1, "RAM 0%");
        assert_eq!(until(4800), "1:20");
        assert_eq!(until(59), "0:01");
    }
}
