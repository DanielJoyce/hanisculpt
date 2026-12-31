// SPDX-License-Identifier: AGPL-3.0-only

//! Where the machine's screens are: iced says how large the one a window is
//! on is, and not where any of them begins. Asked once, for a window that
//! comes up where it was left (`app/window_place.rs`).

/// A screen, or a window, on the plane the screens lie on, in the units the
/// system lays them out in: pixels, and on macOS points.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Rect {
    pub x: f32,
    pub y: f32,
    pub width: f32,
    pub height: f32,
}

/// Whether [`Rect`] is in points, which are logical pixels, and not in
/// pixels.
pub const IN_POINTS: bool = cfg!(target_os = "macos");

/// Every screen, the main one first; none where it cannot be asked.
#[cfg(target_os = "linux")]
pub fn all() -> Vec<Rect> {
    use x11rb::protocol::randr::ConnectionExt;
    let asked = || -> Result<Vec<Rect>, Box<dyn std::error::Error>> {
        let (connection, at) = x11rb::connect(None)?;
        let root = x11rb::connection::Connection::setup(&connection).roots[at].root;
        let mut found = connection.randr_get_monitors(root, true)?.reply()?.monitors;
        found.sort_by_key(|monitor| !monitor.primary);
        let rect = |monitor: &x11rb::protocol::randr::MonitorInfo| Rect {
            x: f32::from(monitor.x),
            y: f32::from(monitor.y),
            width: f32::from(monitor.width),
            height: f32::from(monitor.height),
        };
        Ok(found.iter().map(rect).collect())
    };
    asked().unwrap_or_default()
}

#[cfg(target_os = "windows")]
pub fn all() -> Vec<Rect> {
    use windows_sys::Win32::Foundation::{LPARAM, RECT};
    use windows_sys::Win32::Graphics::Gdi::{EnumDisplayMonitors, HDC, HMONITOR};

    unsafe extern "system" fn one(_: HMONITOR, _: HDC, at: *mut RECT, found: LPARAM) -> i32 {
        // SAFETY: `found` is the vector below, which outlives the call that
        // calls this and is used by nothing else during it; `at` is the
        // system's own, for the length of this call.
        let (found, at) = unsafe { (&mut *(found as *mut Vec<Rect>), &*at) };
        found.push(Rect {
            x: at.left as f32,
            y: at.top as f32,
            width: (at.right - at.left) as f32,
            height: (at.bottom - at.top) as f32,
        });
        1
    }

    let mut found: Vec<Rect> = Vec::new();
    // SAFETY: no device context and no clip, which are allowed to be null;
    // `one` is given the vector's address, which is live for the call.
    unsafe {
        EnumDisplayMonitors(
            std::ptr::null_mut(),
            std::ptr::null(),
            Some(one),
            &raw mut found as LPARAM,
        );
    }
    // The main screen begins at nothing, by definition.
    found.sort_by_key(|screen| (screen.x, screen.y) != (0.0, 0.0));
    found
}

#[cfg(target_os = "macos")]
pub fn all() -> Vec<Rect> {
    #[repr(C)]
    struct Bounds {
        x: f64,
        y: f64,
        width: f64,
        height: f64,
    }

    #[link(name = "CoreGraphics", kind = "framework")]
    unsafe extern "C" {
        fn CGGetActiveDisplayList(most: u32, displays: *mut u32, count: *mut u32) -> i32;
        fn CGDisplayBounds(display: u32) -> Bounds;
    }

    let mut displays = [0_u32; 32];
    let mut count = 0_u32;
    // SAFETY: it writes no more than the most it is given, which is the
    // array's length, and the count.
    let failed =
        unsafe { CGGetActiveDisplayList(displays.len() as u32, displays.as_mut_ptr(), &mut count) };
    if failed != 0 {
        return Vec::new();
    }
    // The main display is the first, as it is documented.
    let found = displays.iter().take(count as usize);
    found
        .map(|display| {
            // SAFETY: a display just listed; one gone since has no bounds.
            let at = unsafe { CGDisplayBounds(*display) };
            Rect {
                x: at.x as f32,
                y: at.y as f32,
                width: at.width as f32,
                height: at.height as f32,
            }
        })
        .collect()
}

#[cfg(not(any(target_os = "linux", target_os = "windows", target_os = "macos")))]
pub fn all() -> Vec<Rect> {
    Vec::new()
}
