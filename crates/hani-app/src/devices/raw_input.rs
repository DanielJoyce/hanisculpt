// SPDX-License-Identifier: AGPL-3.0-only

//! Reading a HID device on Windows, the way `input_watch` reads one on Linux.
//!
//! Both the stylus and the puck arrive here. Neither goes through the window
//! system: iced 0.14 drops winit's `force` field and winit has no pen pressure
//! on the desktop at all, so the pen has to be read below the toolkit -- and
//! once one device is being read that way the other may as well be, rather
//! than having two unrelated input paths to reason about.
//!
//! # Why this shares helpers and not a thread
//!
//! `input_watch` on Linux is shared because SCANNING is expensive: thirty
//! event nodes, reopened twice a second, is real work and doing it twice would
//! be twice the work. Raw Input has no scan. The OS pushes reports at a window
//! and a blocked `GetMessageW` costs a thread and nothing else, so each backend
//! owns its own window and pump and there is no shared mutable state, no
//! registration protocol and no ordering between them. What is shared is the
//! part that is genuinely identical: creating the sink, and asking Windows what
//! a report says.
//!
//! # Why `HidP_*` and not a report descriptor parser
//!
//! HID reports are vendor specific and the descriptor that explains them is a
//! small language. Windows has already parsed it. Asking by usage --
//! [`Preparsed::value`], [`Preparsed::button`] -- means a tablet and a puck are
//! read by the same few functions, and a device with an unusual report layout
//! is the OS's problem rather than ours.

use std::mem::offset_of;

use super::hid::{self, Reading};
use windows_sys::Win32::Devices::HumanInterfaceDevice::{
    HIDP_BUTTON_CAPS, HIDP_CAPS, HIDP_STATUS_SUCCESS, HIDP_VALUE_CAPS, HidP_GetButtonCaps,
    HidP_GetCaps, HidP_GetUsageValue, HidP_GetUsages, HidP_GetValueCaps, HidP_Input,
    PHIDP_PREPARSED_DATA,
};
use windows_sys::Win32::Foundation::{GetLastError, HANDLE, HWND, LPARAM, LRESULT, WPARAM};
use windows_sys::Win32::UI::Input::{
    GetRawInputData, GetRawInputDeviceInfoW, GetRawInputDeviceList, HRAWINPUT, RAWHID, RAWINPUT,
    RAWINPUTDEVICE, RAWINPUTDEVICELIST, RAWINPUTHEADER, RID_DEVICE_INFO, RID_INPUT,
    RIDEV_INPUTSINK, RIDI_DEVICEINFO, RIDI_DEVICENAME, RIDI_PREPARSEDDATA, RIM_TYPEHID,
    RegisterRawInputDevices,
};
use windows_sys::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DefWindowProcW, DispatchMessageW, GetMessageW, HWND_MESSAGE, MSG,
    RegisterClassW, WM_INPUT, WNDCLASSW,
};

/// HID usage pages this application reads from.
pub const PAGE_GENERIC: u16 = 0x01;
pub const PAGE_DIGITIZER: u16 = 0x0D;

/// Why [`pump`] could not start, in words a panel can show.
///
/// Each carries the `GetLastError` code, because on a machine nobody here can
/// reach that number is the whole difference between a guess and a diagnosis.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PumpFailure {
    /// The message-only sink window could not be created.
    Window(u32),
    /// No usage could be registered. Every `(page, usage, error)` that failed.
    Registration(Vec<(u16, u16, u32)>),
}

impl std::fmt::Display for PumpFailure {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            PumpFailure::Window(error) => {
                write!(f, "the Raw Input sink window could not be created (error {error})")
            }
            PumpFailure::Registration(failed) => {
                write!(f, "Raw Input refused every registration:")?;
                for (page, usage, error) in failed {
                    write!(f, " page {page:#04X} usage {usage:#04X} error {error};")?;
                }
                Ok(())
            }
        }
    }
}

/// Read one kind of device until the process ends, handing every report to
/// `on_report` along with the parsed descriptor it should be read against.
///
/// Returns only on failure, and says why: a device that cannot be read must
/// never stop the application starting, but a pipe that failed to set up must
/// not sit behind a panel saying the device was found. The caller records the
/// failure where its panel can show it. `Ok` is the message loop ending, which
/// only `WM_QUIT` does.
///
/// `class` must be unique per caller. Registering a window class twice fails,
/// and two devices read on two threads need two windows.
pub fn pump(
    class: &str,
    usages: &[(u16, u16)],
    on_report: impl Fn(&Preparsed, &[u8]),
) -> Result<(), PumpFailure> {
    let class_name: Vec<u16> = class.encode_utf16().chain(std::iter::once(0)).collect();
    // SAFETY: a plain C struct of integers, pointers and an optional function,
    // for each of which zero is a value: no style, no instance, no procedure.
    let mut descriptor: WNDCLASSW = unsafe { std::mem::zeroed() };
    descriptor.lpfnWndProc = Some(wndproc);
    descriptor.lpszClassName = class_name.as_ptr();
    // The return is not checked on purpose: the one failure that matters --
    // the class already exists -- is followed by a window creation that then
    // succeeds against it, and any other failure is reported by that creation
    // failing.
    // SAFETY: the pointer is to a live local, and the name in it is
    // `class_name`, which ends in a zero and lives to the end of this function.
    // Windows copies both. `wndproc` has the signature the field asks for.
    unsafe { RegisterClassW(&descriptor) };

    // `HWND_MESSAGE` is a window that is never shown, never focused and never
    // in the taskbar. It exists only to be something Raw Input can deliver to.
    // SAFETY: both names are `class_name`, live and ended by a zero. The
    // parent is the one that means a message-only window, and the menu, the
    // instance and the parameter may each be null.
    let window = unsafe {
        CreateWindowExW(
            0,
            class_name.as_ptr(),
            class_name.as_ptr(),
            0,
            0,
            0,
            0,
            0,
            HWND_MESSAGE,
            std::ptr::null_mut(),
            std::ptr::null_mut(),
            std::ptr::null(),
        )
    };
    if window.is_null() {
        // SAFETY: it asks nothing; it reads this thread's last error.
        return Err(PumpFailure::Window(unsafe { GetLastError() }));
    }

    // One registration per usage, and the pump runs if ANY succeeded. A pen is
    // usage 0x02 on the digitizer page by the HID specification, but a vendor
    // driver may present its top-level collection as 0x01, the plain
    // "digitizer", and a registration for the one would never hear from the
    // other -- so both are asked for. They were asked for in ONE call, and
    // `RegisterRawInputDevices` is all or nothing across its array: one usage
    // Windows would not take would have refused the pen as well, leaving a
    // two-usage registration strictly worse than the one-usage call it
    // replaced. Separately, the one that is refused costs nothing but a log
    // line.
    let mut failed = Vec::new();
    for (usage_page, usage) in usages {
        let device = RAWINPUTDEVICE {
            usUsagePage: *usage_page,
            usUsage: *usage,
            // Delivered even unfocused, which this window always is: without
            // this flag a message-only window receives nothing at all.
            dwFlags: RIDEV_INPUTSINK,
            hwndTarget: window,
        };
        // SAFETY: a pointer to one live `RAWINPUTDEVICE`, said to be one, and
        // its size. The window in it was made above, by this thread.
        let registered =
            unsafe { RegisterRawInputDevices(&device, 1, size_of::<RAWINPUTDEVICE>() as u32) };
        if registered == 0 {
            // SAFETY: as above.
            let error = unsafe { GetLastError() };
            log::warn!(
                "{class}: Raw Input refused page {usage_page:#04X} usage {usage:#04X}, error {error}"
            );
            failed.push((*usage_page, *usage, error));
        }
    }
    if failed.len() == usages.len() {
        return Err(PumpFailure::Registration(failed));
    }

    // SAFETY: a plain C struct of integers and a window handle that may be null.
    let mut message: MSG = unsafe { std::mem::zeroed() };
    // Returns -1 on error, 0 on WM_QUIT, positive otherwise -- so `> 0` is the
    // only correct test, and `!= 0` would spin forever on an error.
    // SAFETY: the pointer is to a live local that is written over; a null window
    // asks for every message of this thread.
    while unsafe { GetMessageW(&mut message, std::ptr::null_mut(), 0, 0) } > 0 {
        if message.message == WM_INPUT {
            deliver(message.lParam as isize as HRAWINPUT, &on_report);
        }
        // SAFETY: the message `GetMessageW` has just filled in.
        unsafe { DispatchMessageW(&message) };
    }
    Ok(())
}

/// Nothing to do: `WM_INPUT` is taken from the message loop rather than from
/// the procedure, so there is no state to keep between them.
///
/// # Safety
///
/// For Windows to call, with a message of a window of this class.
unsafe extern "system" fn wndproc(window: HWND, message: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    // SAFETY: the four arguments as Windows gave them to this procedure.
    unsafe { DefWindowProcW(window, message, w, l) }
}

/// Pull one `WM_INPUT` apart and hand each report inside it to the caller.
///
/// A single message can carry several reports -- `dwCount` above one is a
/// device that batched them -- and dropping the tail would quietly lose input
/// under exactly the fast movement that produces batching.
fn deliver(handle: HRAWINPUT, on_report: &impl Fn(&Preparsed, &[u8])) {
    let header = size_of::<RAWINPUTHEADER>() as u32;
    let mut size = 0u32;
    // SAFETY: `handle` is the one a `WM_INPUT` of this thread carries, good
    // until that message is dispatched, which is after this. A null buffer asks
    // only for the size, which is written to a live local.
    if unsafe { GetRawInputData(handle, RID_INPUT, std::ptr::null_mut(), &mut size, header) } != 0 {
        return;
    }
    let mut buffer = Aligned::of(size);
    // SAFETY: as above, with a buffer of at least the `size` bytes it is said
    // to have, aligned as a `RAWINPUT` is.
    let read = unsafe {
        GetRawInputData(handle, RID_INPUT, buffer.as_mut_ptr().cast(), &mut size, header)
    };
    // Where the reports begin, and so the least there is to read of a HID
    // device's input, whose struct ends in an array of any length.
    let start = offset_of!(RAWINPUT, data) + offset_of!(RAWHID, bRawData);
    if read != size || (read as usize) < start {
        return;
    }

    // Read through the pointer, field by field, and never borrowed whole: a
    // short report's buffer ends before a `RAWINPUT` does, which has room for a
    // mouse's.
    let input = buffer.as_ptr().cast::<RAWINPUT>();
    // SAFETY: the buffer is aligned for a `RAWINPUT` and `start` bytes of it
    // were written, which the header is within.
    let (kind, device) = unsafe { ((*input).header.dwType, (*input).header.hDevice) };
    if kind != RIM_TYPEHID {
        return;
    }
    // SAFETY: as above, for the two counts ahead of the reports. They are the
    // union's field for a HID device, which `kind` says this is.
    let (stride, count) =
        unsafe { ((*input).data.hid.dwSizeHid as usize, (*input).data.hid.dwCount as usize) };
    if count == 0 || stride == 0 {
        return;
    }

    let Some(preparsed) = preparsed(device) else {
        return;
    };
    for report in hid::reports(&buffer.bytes()[..read as usize], start, stride, count) {
        on_report(&preparsed, report);
    }
}

/// Bytes for Windows to write a struct of its own into, aligned for any that
/// is asked for here: a vector of bytes promises an alignment of one.
struct Aligned(Vec<u64>);

const _: () = assert!(align_of::<RAWINPUT>() <= align_of::<u64>());

impl Aligned {
    /// At least `bytes` bytes, all zero.
    fn of(bytes: u32) -> Self {
        Self(vec![0; (bytes as usize).div_ceil(size_of::<u64>())])
    }

    fn as_ptr(&self) -> *const u64 {
        self.0.as_ptr()
    }

    fn as_mut_ptr(&mut self) -> *mut u64 {
        self.0.as_mut_ptr()
    }

    fn bytes(&self) -> &[u8] {
        // SAFETY: the vector's own memory, every byte of it set and borrowed as
        // long as `self` is; a byte has no alignment to keep and no value that
        // is not one.
        unsafe { std::slice::from_raw_parts(self.0.as_ptr().cast(), size_of_val(&self.0[..])) }
    }
}

/// A device's report descriptor as Windows keeps it, parsed: what each `HidP_*`
/// question is asked against.
///
/// A type of its own, so that those can be asked only of what
/// `RIDI_PREPARSEDDATA` gave. They were safe functions that took the address as
/// a number, any number.
pub struct Preparsed(Aligned);

/// The parsed report descriptor of a device, which can be asked about its
/// usages before any report has arrived.
pub fn preparsed(device: HANDLE) -> Option<Preparsed> {
    let mut size = 0u32;
    // SAFETY: a null buffer asks only for the size, which is written to a live
    // local. A device that has gone is an error and no fault.
    unsafe { GetRawInputDeviceInfoW(device, RIDI_PREPARSEDDATA, std::ptr::null_mut(), &mut size) };
    if size == 0 {
        return None;
    }
    let mut buffer = Aligned::of(size);
    // SAFETY: a buffer of at least the `size` bytes it is said to have.
    let read = unsafe {
        GetRawInputDeviceInfoW(device, RIDI_PREPARSEDDATA, buffer.as_mut_ptr().cast(), &mut size)
    };
    // The bytes written, or -1 as a `u32` when the buffer was short.
    if read == u32::MAX || read == 0 { None } else { Some(Preparsed(buffer)) }
}

impl Preparsed {
    fn data(&self) -> PHIDP_PREPARSED_DATA {
        self.0.as_ptr() as PHIDP_PREPARSED_DATA
    }

    /// The value of a usage in this report, if the device carries it, and the
    /// range the device declares for it.
    ///
    /// **`HidP_GetUsageValue` does not sign extend**: see [`hid::Field::read`].
    pub fn value(&self, report: &[u8], usage_page: u16, usage: u16) -> Option<Reading> {
        let mut out = 0u32;
        // SAFETY: the data is what `RIDI_PREPARSEDDATA` gave, alive in `self`.
        // The report is an input of the call, by a pointer to what is not
        // written, and is as long as it is said to be: one of another length
        // than the device's is refused by its status.
        let status = unsafe {
            HidP_GetUsageValue(
                HidP_Input,
                usage_page,
                0,
                usage,
                &mut out,
                self.data(),
                report.as_ptr(),
                report.len() as u32,
            )
        };
        if status != HIDP_STATUS_SUCCESS {
            return None;
        }
        // The first byte of a report is its id, there or nought.
        let fields = self.fields();
        Some(hid::Field::of(&fields, usage_page, usage, report.first().copied())?.read(out))
    }

    /// Whether a button usage is asserted in this report.
    ///
    /// `HidP_GetUsages` fills the usages that are ON, so one the device has but
    /// is not asserting comes back absent. `None` is "this call failed", not
    /// "up".
    pub fn button(&self, report: &[u8], usage_page: u16, usage: u16) -> Option<bool> {
        Some(self.pressed(report, usage_page)?.contains(&usage))
    }

    /// Every button usage asserted in this report, for a caller that wants them
    /// all rather than asking one at a time.
    pub fn pressed(&self, report: &[u8], usage_page: u16) -> Option<Vec<u16>> {
        // Thirty-two is past any puck's button count; for a device with more
        // down at once the call fails, and overflows nothing.
        let mut list = [0u16; 32];
        let mut length = list.len() as u32;
        // A copy, of a few dozen bytes: this call takes its report by a pointer
        // that may be written through, and does not say that it is not.
        let mut report = report.to_vec();
        // SAFETY: the data as in `value`. The report is ours to write, and it
        // and the list are as long as they are said to be.
        let status = unsafe {
            HidP_GetUsages(
                HidP_Input,
                usage_page,
                0,
                list.as_mut_ptr(),
                &mut length,
                self.data(),
                report.as_mut_ptr(),
                report.len() as u32,
            )
        };
        (status == HIDP_STATUS_SUCCESS).then(|| list[..length as usize].to_vec())
    }

    /// The logical range the device declares for a usage, in whichever report.
    ///
    /// Read rather than assumed: a tablet reporting 0..8191 and one reporting
    /// 0..1023 are both ordinary, and assuming either would give the other eight
    /// times the pressure or an eighth of it.
    pub fn range(&self, usage_page: u16, usage: u16) -> Option<(i32, i32)> {
        let fields = self.fields();
        hid::Field::of(&fields, usage_page, usage, None).map(|at| (at.minimum, at.maximum))
    }

    /// How many value fields, and how many buttons, the device declares: the
    /// arrays are per device, and a fixed guess would either truncate a rich
    /// device or waste a page on a plain one.
    fn counts(&self) -> Option<HIDP_CAPS> {
        // SAFETY: a plain C struct of integers.
        let mut caps: HIDP_CAPS = unsafe { std::mem::zeroed() };
        // SAFETY: the data is what `RIDI_PREPARSEDDATA` gave, alive in `self`,
        // and the pointer is to a live local.
        let status = unsafe { HidP_GetCaps(self.data(), &mut caps) };
        (status == HIDP_STATUS_SUCCESS).then_some(caps)
    }

    /// The number fields the device declares; none where it will not say.
    fn fields(&self) -> Vec<hid::Field> {
        let mut count = self.counts().map_or(0, |counts| counts.NumberInputValueCaps);
        if count == 0 {
            return Vec::new();
        }
        // SAFETY: a plain C struct of integers and booleans; zero is each one's
        // nought or `false`.
        let mut caps: Vec<HIDP_VALUE_CAPS> = vec![unsafe { std::mem::zeroed() }; count as usize];
        // SAFETY: the data as in `counts`, with an array of the `count` it is
        // said to have.
        let status =
            unsafe { HidP_GetValueCaps(HidP_Input, caps.as_mut_ptr(), &mut count, self.data()) };
        if status != HIDP_STATUS_SUCCESS {
            return Vec::new();
        }
        let written = caps.iter().take(count as usize);
        written
            .map(|cap| hid::Field {
                report: cap.ReportID,
                page: cap.UsagePage,
                usages: if cap.IsRange {
                    // SAFETY: integers alone in either field of the union, so
                    // any bits are a value; `IsRange` says it is this one.
                    let range = unsafe { cap.Anonymous.Range };
                    range.UsageMin..=range.UsageMax
                } else {
                    // SAFETY: the same, and it is the other.
                    let single = unsafe { cap.Anonymous.NotRange.Usage };
                    single..=single
                },
                bits: cap.BitSize,
                minimum: cap.LogicalMin,
                maximum: cap.LogicalMax,
            })
            .collect()
    }

    /// Whether the device declares a button usage at all, whatever its state.
    ///
    /// [`Self::button`] answers for one report; this answers for the device,
    /// which is what a panel that says "eraser" before the pen has been turned
    /// over needs.
    pub fn has_button(&self, usage_page: u16, usage: u16) -> bool {
        let mut count = self.counts().map_or(0, |counts| counts.NumberInputButtonCaps);
        if count == 0 {
            return false;
        }
        // SAFETY: as in `fields`: integers and booleans.
        let mut caps: Vec<HIDP_BUTTON_CAPS> = vec![unsafe { std::mem::zeroed() }; count as usize];
        // SAFETY: as in `fields`.
        let status =
            unsafe { HidP_GetButtonCaps(HidP_Input, caps.as_mut_ptr(), &mut count, self.data()) };
        if status != HIDP_STATUS_SUCCESS {
            return false;
        }
        caps.iter().take(count as usize).any(|cap| {
            cap.UsagePage == usage_page
                && if cap.IsRange {
                    // SAFETY: integers alone in either field of the union, and
                    // `IsRange` says it is this one.
                    let range = unsafe { cap.Anonymous.Range };
                    (range.UsageMin..=range.UsageMax).contains(&usage)
                } else {
                    // SAFETY: the same, and it is the other.
                    let single = unsafe { cap.Anonymous.NotRange.Usage };
                    single == usage
                }
        })
    }
}

/// One HID device Windows knows about, as Raw Input describes it.
#[derive(Debug, Clone)]
pub struct HidDevice {
    pub handle: HANDLE,
    /// The device interface path, which carries the vendor and product ids
    /// and is the only name available without opening the device.
    pub path: String,
    pub usage_page: u16,
    pub usage: u16,
    pub vendor: u16,
    pub product: u16,
}

/// Every HID device Raw Input can see right now.
///
/// **This is what makes "no tablet found" a statement rather than a default
/// on Windows.** The pen pipe used to be the only thing that ran here: a
/// registration and a message loop, with no enumeration at all, so the device
/// list the panel and the bug report read from stayed empty for every Windows
/// user whether or not a pen was reporting. Mice and keyboards are skipped;
/// they are not HID collections to Raw Input.
pub fn devices() -> Vec<HidDevice> {
    let mut count = 0u32;
    let size = size_of::<RAWINPUTDEVICELIST>() as u32;
    // SAFETY: a null list asks only for the count, which is written to a live
    // local; the size is that of the struct the list is of.
    if unsafe { GetRawInputDeviceList(std::ptr::null_mut(), &mut count, size) } == u32::MAX
        || count == 0
    {
        return Vec::new();
    }
    // SAFETY: a plain C struct of a handle that may be null and an integer.
    let mut list: Vec<RAWINPUTDEVICELIST> = vec![unsafe { std::mem::zeroed() }; count as usize];
    // SAFETY: as above, with room for the `count` it is said to have. A device
    // plugged in since makes it fail and write nothing past that.
    let got = unsafe { GetRawInputDeviceList(list.as_mut_ptr(), &mut count, size) };
    if got == u32::MAX {
        return Vec::new();
    }
    list.truncate(got as usize);

    list.into_iter()
        .filter(|entry| entry.dwType == RIM_TYPEHID)
        .filter_map(|entry| {
            // SAFETY: a plain C struct of integers, and a union of such.
            let mut info: RID_DEVICE_INFO = unsafe { std::mem::zeroed() };
            info.cbSize = size_of::<RID_DEVICE_INFO>() as u32;
            let mut size = info.cbSize;
            // SAFETY: the pointer is to a live struct of the `size` it is said
            // to have, which `cbSize` in it says too.
            let read = unsafe {
                GetRawInputDeviceInfoW(
                    entry.hDevice,
                    RIDI_DEVICEINFO,
                    (&mut info as *mut RID_DEVICE_INFO).cast(),
                    &mut size,
                )
            };
            if read == u32::MAX || info.dwType != RIM_TYPEHID {
                return None;
            }
            // SAFETY: integers alone in every field of the union, and `dwType`
            // says it is this one.
            let hid = unsafe { info.Anonymous.hid };
            Some(HidDevice {
                handle: entry.hDevice,
                path: device_name(entry.hDevice),
                usage_page: hid.usUsagePage,
                usage: hid.usUsage,
                vendor: hid.dwVendorId as u16,
                product: hid.dwProductId as u16,
            })
        })
        .collect()
}

/// The device interface path, or an empty string when Windows will not say.
fn device_name(device: HANDLE) -> String {
    let mut length = 0u32;
    // SAFETY: a null buffer asks only for the length, in characters, which is
    // written to a live local.
    unsafe { GetRawInputDeviceInfoW(device, RIDI_DEVICENAME, std::ptr::null_mut(), &mut length) };
    if length == 0 {
        return String::new();
    }
    let mut buffer: Vec<u16> = vec![0; length as usize];
    // SAFETY: a buffer of the `length` characters it is said to have.
    let read = unsafe {
        GetRawInputDeviceInfoW(device, RIDI_DEVICENAME, buffer.as_mut_ptr().cast(), &mut length)
    };
    if read == u32::MAX {
        return String::new();
    }
    let end = buffer.iter().position(|c| *c == 0).unwrap_or(buffer.len());
    String::from_utf16_lossy(&buffer[..end])
}
