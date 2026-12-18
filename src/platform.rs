//! Small platform boundary for discovering and opening installed applications.

use std::{
    fs,
    path::{Path, PathBuf},
    process::Command,
};

#[cfg(target_os = "macos")]
use std::{
    collections::hash_map::DefaultHasher,
    fs::File,
    hash::{Hash, Hasher},
    io::{BufReader, BufWriter},
    time::UNIX_EPOCH,
};

#[cfg(target_os = "windows")]
use std::{
    collections::hash_map::DefaultHasher,
    hash::{Hash, Hasher},
    time::UNIX_EPOCH,
};

use crate::{plugin::protocol::ApplicationEntry, text_search};

#[derive(Clone, Debug)]
pub struct NativeClipboard {
    pub items: Vec<NativeClipboardItem>,
}

#[derive(Clone, Debug)]
pub struct NativeClipboardItem {
    pub representations: Vec<NativeClipboardRepresentation>,
}

#[derive(Clone, Debug)]
pub struct NativeClipboardRepresentation {
    pub type_name: String,
    pub data: Vec<u8>,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) struct ApplicationTarget {
    process_id: i32,
    #[cfg(target_os = "windows")]
    window: isize,
}

/// Decode a bounded preview directly from an encoded image without allocating
/// a full-resolution pixel buffer first.
#[cfg(target_os = "macos")]
pub fn decode_image_data_thumbnail(bytes: &[u8], max_edge: u32) -> Option<(u32, u32, Vec<u8>)> {
    use objc2_core_foundation::{CFData, kCFAllocatorNull};
    use objc2_image_io::CGImageSource;

    if bytes.is_empty() || max_edge == 0 {
        return None;
    }
    let length = isize::try_from(bytes.len()).ok()?;
    // The source slice remains alive until the ImageIO source has been dropped.
    let data =
        unsafe { CFData::with_bytes_no_copy(None, bytes.as_ptr(), length, kCFAllocatorNull) }?;
    // ImageIO treats the optional dictionary as typed Core Foundation values.
    let source = unsafe { CGImageSource::with_data(&data, None) }?;
    decode_image_source_thumbnail(&source, max_edge)
}

/// Decode a bounded preview directly from a file URL, avoiding a second copy
/// of the encoded file in application memory.
#[cfg(target_os = "macos")]
pub fn decode_image_file_thumbnail(path: &Path, max_edge: u32) -> Option<(u32, u32, Vec<u8>)> {
    use objc2_core_foundation::CFURL;
    use objc2_image_io::CGImageSource;

    if max_edge == 0 {
        return None;
    }
    let url = CFURL::from_file_path(path)?;
    // No options are passed to source creation, so there are no typed values to validate.
    let source = unsafe { CGImageSource::with_url(&url, None) }?;
    decode_image_source_thumbnail(&source, max_edge)
}

#[cfg(target_os = "macos")]
fn decode_image_source_thumbnail(
    source: &objc2_image_io::CGImageSource,
    max_edge: u32,
) -> Option<(u32, u32, Vec<u8>)> {
    use objc2_core_foundation::{
        CFBoolean, CFDictionary, CFMutableDictionary, CFNumber, CFString, CFType,
    };
    use objc2_core_foundation::{CGPoint, CGRect, CGSize};
    use objc2_core_graphics::{
        CGBitmapContextCreate, CGColorSpace, CGContext, CGImage, CGImageAlphaInfo,
        CGImageByteOrderInfo, CGInterpolationQuality,
    };
    use objc2_image_io::{
        kCGImageSourceCreateThumbnailFromImageAlways, kCGImageSourceCreateThumbnailWithTransform,
        kCGImageSourceThumbnailMaxPixelSize,
    };

    // No valid image can have a zero frame count; index 0 is the static image
    // or the first frame of an animated image.
    if unsafe { source.count() } == 0 {
        return None;
    }

    let options = CFMutableDictionary::<CFString, CFType>::empty();
    let create_thumbnail = CFBoolean::new(true);
    let apply_orientation = CFBoolean::new(true);
    let max_pixel_size = CFNumber::new_i32(i32::try_from(max_edge).ok()?);
    // These keys are exported static CFString constants from ImageIO.
    let (create_thumbnail_key, transform_key, max_pixel_size_key) = unsafe {
        (
            kCGImageSourceCreateThumbnailFromImageAlways,
            kCGImageSourceCreateThumbnailWithTransform,
            kCGImageSourceThumbnailMaxPixelSize,
        )
    };
    options.set(create_thumbnail_key, create_thumbnail);
    options.set(transform_key, apply_orientation);
    options.set(max_pixel_size_key, &max_pixel_size);
    let options: &CFDictionary = unsafe { options.cast_unchecked() };

    // The options dictionary contains only the ImageIO keys above with boolean
    // and numeric values, matching their documented Core Foundation types.
    let image = unsafe { source.thumbnail_at_index(0, Some(options)) }?;
    let width = u32::try_from(CGImage::width(Some(&image))).ok()?;
    let height = u32::try_from(CGImage::height(Some(&image))).ok()?;
    let row_bytes = usize::try_from(width).ok()?.checked_mul(4)?;
    let byte_count = row_bytes.checked_mul(usize::try_from(height).ok()?)?;
    if width == 0 || height == 0 || width.max(height) > max_edge {
        return None;
    }

    let color_space = CGColorSpace::new_device_rgb()?;
    let mut pixels = vec![0_u8; byte_count];
    let bitmap_info = CGImageAlphaInfo::PremultipliedLast.0 | CGImageByteOrderInfo::Order32Big.0;
    // The byte slice is sized for the requested 8-bit RGBA bitmap and remains
    // at a stable address until the bitmap context has been dropped.
    let context = unsafe {
        CGBitmapContextCreate(
            pixels.as_mut_ptr().cast(),
            width as usize,
            height as usize,
            8,
            row_bytes,
            Some(&color_space),
            bitmap_info,
        )
    }?;
    CGContext::set_interpolation_quality(Some(&context), CGInterpolationQuality::High);
    // Keep the bitmap context's row order. Flipping its Y axis here makes the
    // raw buffer appear upside down when image::Frame consumes it on macOS.
    CGContext::draw_image(
        Some(&context),
        CGRect::new(
            CGPoint::new(0.0, 0.0),
            CGSize::new(width as f64, height as f64),
        ),
        Some(&image),
    );

    drop(context);
    unsafe { source.remove_cache_at_index(0) };
    Some((width, height, pixels))
}

pub fn discover_apps() -> Vec<ApplicationEntry> {
    let mut apps = Vec::new();

    #[cfg(target_os = "macos")]
    {
        let mut roots = vec![
            PathBuf::from("/Applications"),
            PathBuf::from("/System/Applications"),
            PathBuf::from("/System/Library/CoreServices/Applications"),
        ];
        if let Some(home) = home_dir() {
            roots.push(home.join("Applications"));
        }
        for root in roots {
            scan_macos_apps(&root, 2, &mut apps);
        }
        push_macos_app_bundle(
            PathBuf::from("/System/Library/CoreServices/Finder.app"),
            &mut apps,
        );
    }

    #[cfg(target_os = "linux")]
    {
        let mut roots = Vec::new();
        if let Ok(data_home) = std::env::var("XDG_DATA_HOME") {
            roots.push(PathBuf::from(data_home).join("applications"));
        } else if let Some(home) = home_dir() {
            roots.push(home.join(".local/share/applications"));
        }
        let data_dirs =
            std::env::var("XDG_DATA_DIRS").unwrap_or_else(|_| "/usr/local/share:/usr/share".into());
        roots.extend(
            data_dirs
                .split(':')
                .map(|dir| PathBuf::from(dir).join("applications")),
        );
        for root in roots {
            scan_linux_apps(&root, &mut apps);
        }
    }

    #[cfg(target_os = "windows")]
    {
        // The GPUI background executor uses MTA workers, while the Windows
        // Shell shortcut and icon APIs need an STA apartment. Keep the entire
        // scan on one dedicated STA thread so Shell can resolve every .lnk.
        let windows_apps = std::thread::Builder::new()
            .name("jump1-windows-app-scan".into())
            .spawn(|| {
                let Some(_com) = WindowsComApartment::initialize() else {
                    return Vec::new();
                };
                let jumbo_icon_list = unsafe {
                    windows::Win32::UI::Shell::SHGetImageList::<
                        windows::Win32::UI::Controls::IImageList,
                    >(windows::Win32::UI::Shell::SHIL_JUMBO as i32)
                }
                .ok();
                let mut apps = Vec::new();
                for variable in ["APPDATA", "PROGRAMDATA"] {
                    if let Ok(base) = std::env::var(variable) {
                        scan_windows_shortcuts(
                            &PathBuf::from(base).join("Microsoft/Windows/Start Menu/Programs"),
                            4,
                            jumbo_icon_list.as_ref(),
                            &mut apps,
                        );
                    }
                }
                scan_windows_start_apps(&mut apps, jumbo_icon_list.as_ref());
                append_windows_system_apps(&mut apps, jumbo_icon_list.as_ref());
                apps
            })
            .ok()
            .and_then(|worker| worker.join().ok())
            .unwrap_or_default();
        apps.extend(windows_apps);
        let mut seen_names = std::collections::HashSet::new();
        apps.retain(|app| seen_names.insert(text_search::normalize(&app.name)));
    }

    apps.sort_by(|left, right| left.path.cmp(&right.path));
    apps.dedup_by(|left, right| left.path == right.path);
    apps.sort_by(|left, right| left.name.to_lowercase().cmp(&right.name.to_lowercase()));
    apps
}

/// Watch OS application directories via native filesystem events and invoke
/// `on_change` (debounced) whenever installed applications may have changed.
pub fn watch_installed_apps(on_change: impl Fn() + Send + 'static) {
    let _ = std::thread::Builder::new()
        .name("jump1-app-watcher".into())
        .spawn(move || {
            #[cfg(target_os = "macos")]
            watch_macos_apps(on_change);

            #[cfg(target_os = "windows")]
            watch_windows_apps(on_change);

            #[cfg(not(any(target_os = "macos", target_os = "windows")))]
            watch_linux_apps(on_change);
        });
}

#[cfg(target_os = "macos")]
fn macos_app_watch_dirs() -> Vec<PathBuf> {
    let mut roots = vec![
        PathBuf::from("/Applications"),
        PathBuf::from("/System/Applications"),
    ];
    if let Some(home) = home_dir() {
        roots.push(home.join("Applications"));
    }

    let mut dirs = Vec::new();
    for root in roots {
        if !root.is_dir() {
            continue;
        }
        dirs.push(root.clone());
        if let Ok(entries) = fs::read_dir(&root) {
            for entry in entries.flatten() {
                let path = entry.path();
                if path.is_dir() && path.extension().and_then(|ext| ext.to_str()) != Some("app") {
                    dirs.push(path);
                }
            }
        }
    }
    dirs
}

#[cfg(target_os = "macos")]
fn watch_macos_apps(on_change: impl Fn() + Send + 'static) {
    use std::ffi::{CString, c_char, c_int, c_void};
    use std::os::unix::ffi::OsStrExt;
    use std::time::Duration;

    const O_EVTONLY: c_int = 0x8000;
    const EVFILT_VNODE: i16 = -4;
    const EV_ADD: u16 = 0x0001;
    const EV_ENABLE: u16 = 0x0004;
    const EV_CLEAR: u16 = 0x0020;
    const NOTE_DELETE: u32 = 0x0001;
    const NOTE_WRITE: u32 = 0x0002;
    const NOTE_EXTEND: u32 = 0x0004;
    const NOTE_ATTRIB: u32 = 0x0008;
    const NOTE_LINK: u32 = 0x0010;
    const NOTE_RENAME: u32 = 0x0020;

    #[repr(C)]
    #[derive(Clone, Copy)]
    struct KEvent {
        ident: usize,
        filter: i16,
        flags: u16,
        fflags: u32,
        data: isize,
        udata: *mut c_void,
    }

    #[repr(C)]
    #[derive(Clone, Copy)]
    struct TimeSpec {
        tv_sec: isize,
        tv_nsec: isize,
    }

    unsafe extern "C" {
        fn kqueue() -> c_int;
        fn kevent(
            kq: c_int,
            changelist: *const KEvent,
            nchanges: c_int,
            eventlist: *mut KEvent,
            nevents: c_int,
            timeout: *const TimeSpec,
        ) -> c_int;
        fn open(path: *const c_char, oflag: c_int, ...) -> c_int;
        fn close(fd: c_int) -> c_int;
    }

    let kq = unsafe { kqueue() };
    if kq < 0 {
        return;
    }

    let vnode_flags =
        NOTE_DELETE | NOTE_WRITE | NOTE_EXTEND | NOTE_ATTRIB | NOTE_LINK | NOTE_RENAME;

    loop {
        let mut fds = Vec::new();
        let mut changes = Vec::new();
        for dir in macos_app_watch_dirs() {
            let Ok(c_path) = CString::new(dir.as_os_str().as_bytes()) else {
                continue;
            };
            let fd = unsafe { open(c_path.as_ptr(), O_EVTONLY) };
            if fd >= 0 {
                fds.push(fd);
                changes.push(KEvent {
                    ident: fd as usize,
                    filter: EVFILT_VNODE,
                    flags: EV_ADD | EV_ENABLE | EV_CLEAR,
                    fflags: vnode_flags,
                    data: 0,
                    udata: std::ptr::null_mut(),
                });
            }
        }

        if changes.is_empty() {
            std::thread::sleep(Duration::from_secs(10));
            continue;
        }

        let mut events = [KEvent {
            ident: 0,
            filter: 0,
            flags: 0,
            fflags: 0,
            data: 0,
            udata: std::ptr::null_mut(),
        }; 16];

        let registered = unsafe {
            kevent(
                kq,
                changes.as_ptr(),
                changes.len() as c_int,
                std::ptr::null_mut(),
                0,
                std::ptr::null(),
            )
        };
        if registered < 0 {
            for fd in fds {
                unsafe { close(fd) };
            }
            std::thread::sleep(Duration::from_secs(5));
            continue;
        }

        // Block with 0% CPU until any watched directory changes.
        let count = unsafe {
            kevent(
                kq,
                std::ptr::null(),
                0,
                events.as_mut_ptr(),
                events.len() as c_int,
                std::ptr::null(),
            )
        };

        if count > 0 {
            // Debounce bursts of filesystem events during app installation/update.
            let debounce = TimeSpec {
                tv_sec: 1,
                tv_nsec: 200_000_000,
            };
            loop {
                let more = unsafe {
                    kevent(
                        kq,
                        std::ptr::null(),
                        0,
                        events.as_mut_ptr(),
                        events.len() as c_int,
                        &debounce,
                    )
                };
                if more <= 0 {
                    break;
                }
            }
            on_change();
        }

        for fd in fds {
            unsafe { close(fd) };
        }
    }
}

#[cfg(target_os = "windows")]
fn watch_windows_apps(on_change: impl Fn() + Send + 'static) {
    use std::os::windows::ffi::OsStrExt;
    use std::time::Duration;
    use windows::Win32::Foundation::{HANDLE, WAIT_OBJECT_0};
    use windows::Win32::System::Threading::{INFINITE, WaitForMultipleObjects};
    use windows_sys::Win32::Foundation::INVALID_HANDLE_VALUE;
    use windows_sys::Win32::Storage::FileSystem::{
        FILE_NOTIFY_CHANGE_DIR_NAME, FILE_NOTIFY_CHANGE_FILE_NAME, FILE_NOTIFY_CHANGE_LAST_WRITE,
        FindCloseChangeNotification, FindFirstChangeNotificationW, FindNextChangeNotification,
    };

    let mut handles: Vec<HANDLE> = Vec::new();
    let flags =
        FILE_NOTIFY_CHANGE_FILE_NAME | FILE_NOTIFY_CHANGE_DIR_NAME | FILE_NOTIFY_CHANGE_LAST_WRITE;
    for variable in ["APPDATA", "PROGRAMDATA"] {
        let Ok(base) = std::env::var(variable) else {
            continue;
        };
        let path = PathBuf::from(base).join("Microsoft/Windows/Start Menu/Programs");
        if !path.is_dir() {
            continue;
        }
        let wide: Vec<u16> = path
            .as_os_str()
            .encode_wide()
            .chain(std::iter::once(0))
            .collect();
        let handle = unsafe { FindFirstChangeNotificationW(wide.as_ptr(), 1, flags) };
        if handle != INVALID_HANDLE_VALUE && !handle.is_null() {
            handles.push(HANDLE(handle));
        }
    }

    if handles.is_empty() {
        return;
    }

    loop {
        let wait = unsafe { WaitForMultipleObjects(&handles, false, INFINITE) };
        let index = wait.0.saturating_sub(WAIT_OBJECT_0.0) as usize;
        if index >= handles.len() {
            break;
        }
        // Debounce bursts during installer extraction.
        std::thread::sleep(Duration::from_millis(1200));
        for handle in &handles {
            unsafe {
                FindNextChangeNotification(handle.0);
            }
        }
        on_change();
    }

    for handle in handles {
        unsafe {
            FindCloseChangeNotification(handle.0);
        }
    }
}

#[cfg(not(any(target_os = "macos", target_os = "windows")))]
fn watch_linux_apps(on_change: impl Fn() + Send + 'static) {
    use std::time::{Duration, SystemTime};

    fn snapshot() -> Vec<(PathBuf, Option<SystemTime>)> {
        let mut roots = Vec::new();
        if let Ok(data_home) = std::env::var("XDG_DATA_HOME") {
            roots.push(PathBuf::from(data_home).join("applications"));
        } else if let Some(home) = home_dir() {
            roots.push(home.join(".local/share/applications"));
        }
        let data_dirs =
            std::env::var("XDG_DATA_DIRS").unwrap_or_else(|_| "/usr/local/share:/usr/share".into());
        roots.extend(
            data_dirs
                .split(':')
                .map(|dir| PathBuf::from(dir).join("applications")),
        );
        roots
            .into_iter()
            .map(|path| {
                let modified = fs::metadata(&path).and_then(|meta| meta.modified()).ok();
                (path, modified)
            })
            .collect()
    }

    let mut previous = snapshot();
    loop {
        std::thread::sleep(Duration::from_secs(10));
        let current = snapshot();
        if current != previous {
            previous = current;
            on_change();
        }
    }
}

/// Keep AppKit's native resize behavior without showing its window controls.
#[cfg(target_os = "macos")]
pub fn hide_window_controls(window: &gpui_kit::Window) {
    use objc2_app_kit::{NSView, NSWindowButton};
    use raw_window_handle::{HasWindowHandle, RawWindowHandle};

    let Ok(handle) = HasWindowHandle::window_handle(window) else {
        return;
    };
    let RawWindowHandle::AppKit(handle) = handle.as_raw() else {
        return;
    };
    // The AppKit handle owns this view for the lifetime of `window`.
    let view = unsafe { &*handle.ns_view.as_ptr().cast::<NSView>() };
    let Some(native_window) = view.window() else {
        return;
    };
    for button in [
        NSWindowButton::CloseButton,
        NSWindowButton::MiniaturizeButton,
        NSWindowButton::ZoomButton,
    ] {
        if let Some(control) = native_window.standardWindowButton(button) {
            control.setHidden(true);
        }
    }
}

pub(crate) fn present_window(window: &gpui_kit::Window) {
    #[cfg(target_os = "macos")]
    {
        use objc2_app_kit::NSView;
        use raw_window_handle::{HasWindowHandle, RawWindowHandle};

        if let Ok(handle) = HasWindowHandle::window_handle(window)
            && let RawWindowHandle::AppKit(handle) = handle.as_raw()
        {
            objc2::rc::autoreleasepool(|_| {
                let view = unsafe { &*handle.ns_view.as_ptr().cast::<NSView>() };
                if let Some(native_window) = view.window() {
                    if native_window.isMiniaturized() {
                        native_window.deminiaturize(None);
                    }
                    native_window.makeKeyAndOrderFront(None);
                }
            });
            return;
        }
    }
    window.activate_window();
}

pub(crate) fn set_window_aspect_ratio(window: &gpui_kit::Window, aspect_ratio: f32) {
    if !aspect_ratio.is_finite() || aspect_ratio <= 0. {
        return;
    }

    #[cfg(target_os = "macos")]
    {
        use objc2_app_kit::NSView;
        use objc2_foundation::NSSize;
        use raw_window_handle::{HasWindowHandle, RawWindowHandle};

        let Ok(handle) = HasWindowHandle::window_handle(window) else {
            return;
        };
        let RawWindowHandle::AppKit(handle) = handle.as_raw() else {
            return;
        };
        let view = unsafe { &*handle.ns_view.as_ptr().cast::<NSView>() };
        if let Some(native_window) = view.window() {
            native_window.setAspectRatio(NSSize::new(aspect_ratio as f64, 1.0));
        }
    }

    #[cfg(target_os = "windows")]
    windows_platform::set_window_aspect_ratio(window, aspect_ratio);

    #[cfg(not(any(target_os = "macos", target_os = "windows")))]
    let _ = window;
}

pub(crate) fn set_window_always_on_top(window: &gpui_kit::Window) {
    #[cfg(target_os = "macos")]
    {
        use objc2_app_kit::{NSPopUpMenuWindowLevel, NSView, NSWindowCollectionBehavior};
        use raw_window_handle::{HasWindowHandle, RawWindowHandle};

        let Ok(handle) = HasWindowHandle::window_handle(window) else {
            return;
        };
        let RawWindowHandle::AppKit(handle) = handle.as_raw() else {
            return;
        };
        // The AppKit handle owns this view for the lifetime of `window`.
        let view = unsafe { &*handle.ns_view.as_ptr().cast::<NSView>() };
        let Some(native_window) = view.window() else {
            return;
        };
        native_window.setLevel(NSPopUpMenuWindowLevel);
        native_window.setCollectionBehavior(
            NSWindowCollectionBehavior::CanJoinAllSpaces
                | NSWindowCollectionBehavior::FullScreenAuxiliary,
        );
    }

    #[cfg(target_os = "windows")]
    windows_platform::set_window_always_on_top(window);

    #[cfg(not(any(target_os = "macos", target_os = "windows")))]
    let _ = window;
}

/// Configure the main launcher window as a floating overlay panel that can
/// appear over full-screen apps, other Mission Control spaces, and modal sheets.
#[cfg(target_os = "macos")]
pub fn configure_launcher_panel(window: &gpui_kit::Window) {
    use objc2::{msg_send, runtime::NSObjectProtocol, sel};
    use objc2_app_kit::{NSPopUpMenuWindowLevel, NSView, NSWindowCollectionBehavior};
    use raw_window_handle::{HasWindowHandle, RawWindowHandle};

    let Ok(handle) = HasWindowHandle::window_handle(window) else {
        return;
    };
    let RawWindowHandle::AppKit(handle) = handle.as_raw() else {
        return;
    };
    objc2::rc::autoreleasepool(|_| {
        // The AppKit handle owns this view for the lifetime of `window`.
        let view = unsafe { &*handle.ns_view.as_ptr().cast::<NSView>() };
        let Some(native_window) = view.window() else {
            return;
        };
        native_window.setLevel(NSPopUpMenuWindowLevel);
        native_window.setCollectionBehavior(
            NSWindowCollectionBehavior::CanJoinAllSpaces
                | NSWindowCollectionBehavior::FullScreenAuxiliary
                | NSWindowCollectionBehavior::Stationary
                | NSWindowCollectionBehavior::IgnoresCycle,
        );
        native_window.setHidesOnDeactivate(false);
        if native_window.respondsToSelector(sel!(setFloatingPanel:)) {
            let _: () = unsafe { msg_send![&*native_window, setFloatingPanel: true] };
        }
        if native_window.respondsToSelector(sel!(setWorksWhenModal:)) {
            let _: () = unsafe { msg_send![&*native_window, setWorksWhenModal: true] };
        }
    });
}

#[cfg(target_os = "macos")]
pub fn center_window_on_pointer(window: &gpui_kit::Window) {
    use objc2::MainThreadMarker;
    use objc2_app_kit::{NSEvent, NSScreen, NSView};
    use objc2_foundation::NSPoint;
    use raw_window_handle::{HasWindowHandle, RawWindowHandle};

    let Some(main_thread) = MainThreadMarker::new() else {
        return;
    };
    let Ok(handle) = HasWindowHandle::window_handle(window) else {
        return;
    };
    let RawWindowHandle::AppKit(handle) = handle.as_raw() else {
        return;
    };
    // The AppKit handle owns this view for the lifetime of `window`.
    let view = unsafe { &*handle.ns_view.as_ptr().cast::<NSView>() };
    let Some(native_window) = view.window() else {
        return;
    };

    let pointer = NSEvent::mouseLocation();
    let screens = NSScreen::screens(main_thread);
    let pointer_screen = (0..screens.count()).find_map(|index| {
        let screen = screens.objectAtIndex(index);
        let frame = screen.frame();
        let contains_pointer = pointer.x >= frame.origin.x
            && pointer.x < frame.origin.x + frame.size.width
            && pointer.y >= frame.origin.y
            && pointer.y < frame.origin.y + frame.size.height;
        contains_pointer.then_some(screen)
    });
    let Some(screen) = pointer_screen
        .or_else(|| native_window.screen())
        .or_else(|| NSScreen::mainScreen(main_thread))
    else {
        return;
    };

    let visible_frame = screen.visibleFrame();
    let window_frame = native_window.frame();
    native_window.setFrameOrigin(NSPoint::new(
        visible_frame.origin.x + (visible_frame.size.width - window_frame.size.width) / 2.0,
        visible_frame.origin.y + (visible_frame.size.height - window_frame.size.height) / 2.0,
    ));
}

#[cfg(not(target_os = "macos"))]
pub fn center_window_on_pointer(_window: &gpui_kit::Window) {}

pub fn home_dir() -> Option<PathBuf> {
    std::env::var_os(if cfg!(target_os = "windows") {
        "USERPROFILE"
    } else {
        "HOME"
    })
    .map(PathBuf::from)
}

pub fn preferences_path() -> Option<PathBuf> {
    #[cfg(target_os = "macos")]
    let base = {
        let support_dir = std::env::var_os("HOME")
            .map(PathBuf::from)?
            .join("Library/Application Support");
        relocated_data_dir(
            support_dir.join("io.github.jclee777.jump1"),
            support_dir.join("dev.huandian"),
        )
    };
    #[cfg(target_os = "windows")]
    let base = {
        let app_data = PathBuf::from(std::env::var_os("APPDATA")?);
        relocated_data_dir(app_data.join("Jump1"), app_data.join("HuanDian"))
    };
    #[cfg(not(any(target_os = "macos", target_os = "windows")))]
    let base = {
        let config_dir = std::env::var_os("XDG_CONFIG_HOME")
            .map(PathBuf::from)
            .or_else(|| home_dir().map(|home| home.join(".config")))?;
        relocated_data_dir(config_dir.join("jump1"), config_dir.join("huandian"))
    };
    Some(base.join("preferences.conf"))
}

// Keep existing preferences and plugin data when the product's storage name changes.
fn relocated_data_dir(current: PathBuf, legacy: PathBuf) -> PathBuf {
    if current.exists() || !legacy.exists() {
        return current;
    }

    if std::fs::rename(&legacy, &current).is_ok() {
        current
    } else {
        legacy
    }
}

pub fn plugin_data_dir() -> Option<PathBuf> {
    preferences_path()?
        .parent()
        .map(|path| path.join("plugins"))
}

pub(crate) fn repository_command(path: &Path, args: &[&str]) -> Command {
    let mut command = Command::new("git");
    #[cfg(target_os = "windows")]
    {
        use std::os::windows::process::CommandExt;
        command.creation_flags(0x08000000);
    }
    command
        .current_dir(path)
        .args([
            "--literal-pathspecs",
            "-c",
            "core.quotePath=false",
            "--no-optional-locks",
            "-c",
            "core.fsmonitor=false",
            "-c",
            "core.untrackedCache=false",
        ])
        .args(args)
        .env("GIT_TERMINAL_PROMPT", "0")
        .env("GIT_NO_LAZY_FETCH", "1")
        .env_remove("GIT_DIR")
        .env_remove("GIT_WORK_TREE")
        .env_remove("GIT_INDEX_FILE")
        .env_remove("GIT_COMMON_DIR");
    command
}

fn local_git(path: &Path, args: &[&str]) -> std::io::Result<Vec<u8>> {
    let output = repository_command(path, args).output()?;
    if output.status.success() {
        Ok(output.stdout)
    } else {
        Err(std::io::ErrorKind::Other.into())
    }
}

pub fn git_items(path: &Path, list: crate::plugin::protocol::GitList) -> std::io::Result<Vec<u8>> {
    use crate::plugin::protocol::GitList::*;
    if list == Commits
        && local_git(path, &["rev-parse", "--verify", "HEAD"]).is_err()
        && local_git(path, &["symbolic-ref", "-q", "HEAD"]).is_ok()
    {
        return Ok(vec![]);
    }
    let args: &[&str] = match list {
        Changes => &[
            "status",
            "--porcelain=v1",
            "-z",
            "--untracked-files=all",
            "--ignore-submodules=all",
        ],
        Branches => &[
            "for-each-ref",
            "--sort=-committerdate",
            "--sort=-HEAD",
            "--format=%(HEAD)%00%(refname:lstrip=2)%00%(objectname:short)%00%(subject)",
            "refs/heads",
        ],
        Commits => &[
            "log",
            "-50",
            "--no-show-signature",
            "--no-decorate",
            "--format=%H%x00%as%x00%an%x00%s",
        ],
        Worktrees => &["worktree", "list", "--porcelain", "-z"],
        Stashes => &[
            "stash",
            "list",
            "-50",
            "--no-show-signature",
            "--format=%H%x00%as%x00%gd%x00%s",
        ],
    };
    local_git(path, args)
}

pub fn project_git_status(path: &Path) -> Option<(String, Option<String>)> {
    if !path.join(".git").exists() {
        return None;
    }
    let git = |args: &[&str]| {
        local_git(path, args)
            .ok()
            .map(|bytes| String::from_utf8_lossy(&bytes).into_owned())
    };
    Some((
        git(&[
            "status",
            "--porcelain=v2",
            "--branch",
            "--untracked-files=normal",
            "--ignore-submodules=all",
        ])?,
        git(&["config", "--get", "remote.origin.url"]),
    ))
}

pub fn installed_project_tools() -> Vec<String> {
    [
        "Zed",
        "VS Code",
        "Cursor",
        "IntelliJ IDEA",
        "RustRover",
        "WebStorm",
        "PyCharm",
        "GoLand",
        "Android Studio",
        "OpenCode",
    ]
    .into_iter()
    .filter(|name| project_tool(name).is_some())
    .map(String::from)
    .collect()
}

#[cfg(target_os = "macos")]
fn project_tool(name: &str) -> Option<PathBuf> {
    let name = if name == "VS Code" {
        "Visual Studio Code"
    } else {
        name
    };
    let bundle = format!("{name}.app");
    [
        Some(PathBuf::from("/Applications")),
        home_dir().map(|home| home.join("Applications")),
    ]
    .into_iter()
    .flatten()
    .map(|dir| dir.join(&bundle))
    .find(|p| p.is_dir())
}

#[cfg(target_os = "windows")]
fn project_tool(name: &str) -> Option<PathBuf> {
    let local = std::env::var_os("LOCALAPPDATA").map(PathBuf::from);
    let roots = [
        std::env::var_os("ProgramFiles").map(PathBuf::from),
        local.as_ref().map(|p| p.join("Programs")),
        local,
    ];
    for root in roots.into_iter().flatten() {
        let relative = match name {
            "Zed" => "Zed/Zed.exe",
            "VS Code" => "Microsoft VS Code/Code.exe",
            "Cursor" => "cursor/Cursor.exe",
            "Android Studio" => "Android/Android Studio/bin/studio64.exe",
            "OpenCode" => continue,
            _ => {
                let exe = match name {
                    "IntelliJ IDEA" => "idea64.exe",
                    "WebStorm" => "webstorm64.exe",
                    "RustRover" => "rustrover64.exe",
                    "PyCharm" => "pycharm64.exe",
                    "GoLand" => "goland64.exe",
                    _ => return None,
                };
                if let Ok(entries) = fs::read_dir(root.join("JetBrains"))
                    && let Some(path) = entries
                        .flatten()
                        .map(|e| e.path().join("bin").join(exe))
                        .filter(|p| p.is_file())
                        .max()
                {
                    return Some(path);
                }
                continue;
            }
        };
        let path = root.join(relative);
        if path.is_file() {
            return Some(path);
        }
    }
    None
}

#[cfg(not(any(target_os = "windows", target_os = "macos")))]
fn project_tool(_: &str) -> Option<PathBuf> {
    None
}

pub fn open_project_tool(path: &Path, tool: &str) -> std::io::Result<()> {
    let folder = if path.is_file() {
        path.parent().unwrap_or(path)
    } else {
        path
    };
    let mut command = if tool == "terminal" {
        #[cfg(target_os = "macos")]
        let mut cmd = Command::new("/usr/bin/open");
        #[cfg(target_os = "macos")]
        cmd.args(["-a", "Terminal"]).arg(folder);
        #[cfg(target_os = "windows")]
        let mut cmd = Command::new("cmd.exe");
        #[cfg(target_os = "windows")]
        {
            use std::os::windows::process::CommandExt;
            cmd.arg("/d").current_dir(folder).creation_flags(0x10);
        }
        #[cfg(not(any(target_os = "windows", target_os = "macos")))]
        let mut cmd = Command::new("x-terminal-emulator");
        #[cfg(not(any(target_os = "windows", target_os = "macos")))]
        cmd.current_dir(folder);
        cmd
    } else {
        let app = project_tool(tool).ok_or(std::io::ErrorKind::NotFound)?;
        #[cfg(target_os = "macos")]
        {
            let mut cmd = Command::new("/usr/bin/open");
            if tool == "OpenCode" {
                cmd.args(["-n", "-a"])
                    .arg(app)
                    .args(["--args", "--directory"])
                    .arg(folder);
            } else {
                cmd.arg("-a").arg(app).arg(path);
            }
            cmd
        }
        #[cfg(not(target_os = "macos"))]
        {
            let mut cmd = Command::new(app);
            cmd.arg(path);
            cmd
        }
    };
    command.spawn().map(|_| ())
}

pub fn open_path(path: &Path) -> Result<(), String> {
    #[cfg(target_os = "macos")]
    let mut command = Command::new("open");
    #[cfg(target_os = "linux")]
    let mut command = Command::new("xdg-open");
    #[cfg(target_os = "windows")]
    let mut command = Command::new("explorer.exe");

    command
        .arg(path)
        .spawn()
        .map(|_| ())
        .map_err(|error| error.to_string())
}

pub fn reveal_in_file_manager(path: &Path) -> Result<(), String> {
    #[cfg(target_os = "macos")]
    {
        let mut command = Command::new("open");
        if !path.is_dir() {
            command.arg("-R");
        }
        return command
            .arg(path)
            .spawn()
            .map(|_| ())
            .map_err(|error| error.to_string());
    }

    #[cfg(target_os = "windows")]
    {
        let mut command = Command::new("explorer.exe");
        if path.is_dir() {
            command.arg(path);
        } else {
            command.arg(format!("/select,{}", path.display()));
        }
        return command
            .spawn()
            .map(|_| ())
            .map_err(|error| error.to_string());
    }

    #[cfg(target_os = "linux")]
    {
        let target = if path.is_dir() {
            path
        } else {
            path.parent().unwrap_or(path)
        };
        return Command::new("xdg-open")
            .arg(target)
            .spawn()
            .map(|_| ())
            .map_err(|error| error.to_string());
    }
}

pub fn open_url(url: &str) -> Result<(), String> {
    #[cfg(target_os = "macos")]
    let mut command = Command::new("open");
    #[cfg(target_os = "linux")]
    let mut command = Command::new("xdg-open");
    #[cfg(target_os = "windows")]
    let mut command = {
        let mut command = Command::new("rundll32.exe");
        command.arg("url.dll,FileProtocolHandler");
        command
    };

    command
        .arg(url)
        .spawn()
        .map(|_| ())
        .map_err(|error| error.to_string())
}

pub fn launch_app(app: &ApplicationEntry) -> Result<(), String> {
    #[cfg(target_os = "linux")]
    {
        return Command::new("gio")
            .arg("launch")
            .arg(&app.path)
            .spawn()
            .map(|_| ())
            .map_err(|error| error.to_string());
    }

    #[cfg(target_os = "windows")]
    {
        return windows_platform::launch_shortcut(&app.path);
    }

    #[cfg(not(any(target_os = "linux", target_os = "windows")))]
    {
        open_path(&app.path)
    }
}

pub fn trigger_copy() -> Result<(), String> {
    #[cfg(target_os = "macos")]
    {
        return macos_trigger_shortcut(8);
    }

    #[cfg(target_os = "windows")]
    {
        return windows_trigger_shortcut(0x43);
    }

    #[cfg(target_os = "linux")]
    {
        return Command::new("xdotool")
            .args(["key", "--clearmodifiers", "ctrl+c"])
            .spawn()
            .map(|_| ())
            .map_err(|error| error.to_string());
    }

    #[allow(unreachable_code)]
    Err("copy simulation is unavailable on this platform".into())
}

pub fn trigger_paste() -> Result<(), String> {
    #[cfg(target_os = "macos")]
    {
        return macos_trigger_shortcut(9);
    }
    #[cfg(target_os = "windows")]
    {
        return windows_trigger_shortcut(0x56);
    }
    #[cfg(target_os = "linux")]
    {
        return Command::new("xdotool")
            .args(["key", "--clearmodifiers", "ctrl+v"])
            .spawn()
            .map(|_| ())
            .map_err(|error| error.to_string());
    }
    #[allow(unreachable_code)]
    Err("paste simulation is unavailable on this platform".into())
}

pub fn read_native_clipboard() -> Option<NativeClipboard> {
    #[cfg(target_os = "macos")]
    {
        use objc2::rc::autoreleasepool;
        use objc2_app_kit::NSPasteboard;

        const MAX_NATIVE_BYTES: usize = 4 * 1024 * 1024;
        return autoreleasepool(|_| {
            let pasteboard = NSPasteboard::generalPasteboard();
            let mut total_bytes: usize = 0;
            let mut items = Vec::new();
            for item in pasteboard.pasteboardItems()?.iter() {
                let types = item.types();
                let has_compressed_image = types.iter().any(|data_type| {
                    let name = data_type.to_string();
                    name == "public.png" || name == "public.jpeg"
                });
                let mut representations = Vec::new();
                for data_type in types.iter() {
                    let type_name = data_type.to_string();
                    if type_name.starts_with("dyn.")
                        || type_name == "org.nspasteboard.ConcealedType"
                        || (has_compressed_image
                            && (type_name == "public.tiff"
                                || type_name == "NeXT TIFF v4.0 pasteboard type"))
                    {
                        continue;
                    }
                    let Some(data) = item.dataForType(&data_type) else {
                        continue;
                    };
                    total_bytes = total_bytes.checked_add(data.length())?;
                    if total_bytes > MAX_NATIVE_BYTES {
                        return None;
                    }
                    representations.push(NativeClipboardRepresentation {
                        type_name,
                        data: data.to_vec(),
                    });
                }
                if !representations.is_empty() {
                    items.push(NativeClipboardItem { representations });
                }
            }
            (!items.is_empty()).then_some(NativeClipboard { items })
        });
    }

    #[cfg(not(target_os = "macos"))]
    {
        None
    }
}

pub fn native_clipboard_change_count() -> Option<isize> {
    #[cfg(target_os = "macos")]
    {
        return objc2::rc::autoreleasepool(|_| {
            Some(objc2_app_kit::NSPasteboard::generalPasteboard().changeCount())
        });
    }
    #[cfg(not(target_os = "macos"))]
    None
}

pub fn native_clipboard_is_concealed() -> bool {
    #[cfg(target_os = "macos")]
    {
        use objc2_app_kit::NSPasteboard;

        return objc2::rc::autoreleasepool(|_| {
            NSPasteboard::generalPasteboard()
                .pasteboardItems()
                .is_some_and(|items| {
                    items.iter().any(|item| {
                        item.types().iter().any(|data_type| {
                            data_type.to_string() == "org.nspasteboard.ConcealedType"
                        })
                    })
                })
        });
    }
    #[cfg(not(target_os = "macos"))]
    false
}

pub fn write_native_clipboard(clipboard: &NativeClipboard) -> Result<(), String> {
    #[cfg(target_os = "macos")]
    {
        use objc2::{rc::Retained, runtime::ProtocolObject};
        use objc2_app_kit::{NSPasteboard, NSPasteboardItem, NSPasteboardWriting};
        use objc2_foundation::{NSArray, NSData, NSString};

        if clipboard.items.is_empty() {
            return Err("clipboard item has no representations".into());
        }
        let pasteboard = NSPasteboard::generalPasteboard();
        let mut file_objects: Vec<Retained<ProtocolObject<dyn NSPasteboardWriting>>> = Vec::new();
        let mut wrote_data = false;
        pasteboard.clearContents();
        for native_item in &clipboard.items {
            for representation in &native_item.representations {
                let data_type = NSString::from_str(&representation.type_name);
                let data = NSData::with_bytes(&representation.data);
                if representation.type_name == "public.file-url" {
                    let item = NSPasteboardItem::new();
                    if !item.setData_forType(&data, &data_type) {
                        return Err("could not write file URL clipboard item".into());
                    }
                    file_objects.push(ProtocolObject::from_retained(item));
                    continue;
                }
                if !pasteboard.setData_forType(Some(&data), &data_type) {
                    return Err(format!(
                        "could not write clipboard type {}",
                        representation.type_name
                    ));
                }
                wrote_data = true;
            }
        }
        if !file_objects.is_empty()
            && !pasteboard.writeObjects(&NSArray::from_retained_slice(&file_objects))
        {
            return Err("could not write file URL clipboard items".into());
        }
        if wrote_data || !file_objects.is_empty() {
            return Ok(());
        }
        return Err("clipboard item has no writable representations".into());
    }

    #[cfg(not(target_os = "macos"))]
    {
        let _ = clipboard;
        Err("native clipboard is unavailable on this platform".into())
    }
}

pub(crate) fn frontmost_application() -> Option<ApplicationTarget> {
    #[cfg(target_os = "macos")]
    {
        use objc2_app_kit::NSWorkspace;

        return objc2::rc::autoreleasepool(|_| {
            let application = NSWorkspace::sharedWorkspace().frontmostApplication()?;
            let pid = application.processIdentifier();
            (pid > 0 && pid != std::process::id() as i32)
                .then_some(ApplicationTarget { process_id: pid })
        });
    }

    #[cfg(target_os = "windows")]
    {
        return windows_platform::frontmost_application();
    }

    #[cfg(not(any(target_os = "macos", target_os = "windows")))]
    {
        None
    }
}

pub(crate) fn is_frontmost_application(target: ApplicationTarget) -> bool {
    frontmost_application().is_some_and(|active| active.process_id == target.process_id)
}

pub(crate) fn activate_application(target: ApplicationTarget) -> Result<(), String> {
    #[cfg(target_os = "macos")]
    {
        use objc2_app_kit::{NSApplicationActivationOptions, NSRunningApplication};

        let application =
            NSRunningApplication::runningApplicationWithProcessIdentifier(target.process_id)
                .ok_or_else(|| {
                    format!(
                        "application process {} is no longer running",
                        target.process_id
                    )
                })?;
        if application.activateWithOptions(NSApplicationActivationOptions::ActivateAllWindows) {
            return Ok(());
        }
        return Err(format!(
            "macOS refused to activate application process {}",
            target.process_id
        ));
    }

    #[cfg(target_os = "windows")]
    {
        return windows_platform::activate_application(target);
    }

    #[cfg(not(any(target_os = "macos", target_os = "windows")))]
    {
        let _ = target;
        Err("application activation is unavailable on this platform".into())
    }
}

pub(crate) fn is_panel_visible(window: &gpui_kit::Window) -> bool {
    #[cfg(target_os = "macos")]
    {
        use objc2_app_kit::NSView;
        use raw_window_handle::{HasWindowHandle, RawWindowHandle};

        let Ok(handle) = HasWindowHandle::window_handle(window) else {
            return window.is_window_active();
        };
        let RawWindowHandle::AppKit(handle) = handle.as_raw() else {
            return window.is_window_active();
        };
        return objc2::rc::autoreleasepool(|_| {
            let view = unsafe { &*handle.ns_view.as_ptr().cast::<NSView>() };
            view.window()
                .is_some_and(|native_window| native_window.isVisible())
        });
    }

    #[cfg(target_os = "windows")]
    {
        windows_platform::is_panel_visible(window)
    }

    #[cfg(not(any(target_os = "macos", target_os = "windows")))]
    {
        window.is_window_active()
    }
}

pub(crate) fn hide_panel_window(window: &gpui_kit::Window) {
    #[cfg(target_os = "macos")]
    {
        use objc2_app_kit::NSView;
        use raw_window_handle::{HasWindowHandle, RawWindowHandle};

        let Ok(handle) = HasWindowHandle::window_handle(window) else {
            return;
        };
        let RawWindowHandle::AppKit(handle) = handle.as_raw() else {
            return;
        };
        // Hide only the launcher panel so pinned clipboard windows stay visible.
        objc2::rc::autoreleasepool(|_| {
            let view = unsafe { &*handle.ns_view.as_ptr().cast::<NSView>() };
            if let Some(native_window) = view.window() {
                native_window.orderOut(None);
            }
        });
    }

    #[cfg(target_os = "windows")]
    windows_platform::hide_panel_window(window);

    #[cfg(not(any(target_os = "macos", target_os = "windows")))]
    let _ = window;
}

#[cfg(target_os = "windows")]
pub(crate) fn install_tray_icon(window: &gpui_kit::Window) {
    windows_platform::install_tray_icon(window);
}

#[cfg(target_os = "macos")]
#[link(name = "Carbon", kind = "framework")]
unsafe extern "C" {
    fn IsSecureEventInputEnabled() -> u8;
}

pub(crate) fn secure_input_enabled() -> bool {
    #[cfg(target_os = "macos")]
    {
        unsafe { IsSecureEventInputEnabled() != 0 }
    }
    #[cfg(not(target_os = "macos"))]
    {
        false
    }
}

pub(crate) fn show_panel_window(window: &gpui_kit::Window) {
    #[cfg(target_os = "macos")]
    {
        use objc2::{class, msg_send, runtime::AnyObject, sel};
        use objc2_app_kit::{
            NSApplicationActivationOptions, NSRunningApplication, NSView, NSWindowStyleMask,
        };
        use raw_window_handle::{HasWindowHandle, RawWindowHandle};

        let Ok(handle) = HasWindowHandle::window_handle(window) else {
            return;
        };
        let RawWindowHandle::AppKit(handle) = handle.as_raw() else {
            return;
        };
        objc2::rc::autoreleasepool(|_| {
            let secure_input = secure_input_enabled();
            if !secure_input {
                let app: *mut AnyObject =
                    unsafe { msg_send![class!(NSApplication), sharedApplication] };
                if !app.is_null() {
                    let app = unsafe { &*app };
                    let responds_to_activate: bool =
                        unsafe { msg_send![app, respondsToSelector: sel!(activate)] };
                    if responds_to_activate {
                        let _: () = unsafe { msg_send![app, activate] };
                    }
                    let _: () = unsafe { msg_send![app, activateIgnoringOtherApps: true] };
                }
                let _ = NSRunningApplication::currentApplication()
                    .activateWithOptions(NSApplicationActivationOptions::ActivateAllWindows);
            }
            let view = unsafe { &*handle.ns_view.as_ptr().cast::<NSView>() };
            if let Some(native_window) = view.window() {
                // While another app owns secure keyboard input (for example a terminal
                // password prompt), macOS may refuse to activate this accessory app. A
                // non-activating panel can still become key and receive typing without
                // stealing app activation; restore the normal style afterwards.
                let mask = native_window.styleMask();
                let adjusted = if secure_input {
                    mask | NSWindowStyleMask::NonactivatingPanel
                } else {
                    mask & !NSWindowStyleMask::NonactivatingPanel
                };
                if adjusted != mask {
                    native_window.setStyleMask(adjusted);
                }
                native_window.orderFrontRegardless();
                native_window.makeKeyAndOrderFront(None);
                let _ = native_window.makeFirstResponder(Some(view));
            }
        });
    }

    #[cfg(target_os = "windows")]
    windows_platform::show_panel_window(window);

    #[cfg(not(any(target_os = "macos", target_os = "windows")))]
    let _ = window;
}

#[cfg(target_os = "windows")]
pub(crate) fn write_file_paths_to_clipboard(
    window: &gpui_kit::Window,
    paths: &[PathBuf],
) -> Result<(), String> {
    windows_platform::write_file_paths_to_clipboard(window, paths)
}

#[cfg(target_os = "windows")]
pub(crate) fn write_image_to_clipboard(
    window: &gpui_kit::Window,
    image: &gpui_kit::Image,
) -> Result<(), String> {
    windows_platform::write_image_to_clipboard(window, image)
}

#[cfg(target_os = "windows")]
pub(crate) fn acquire_single_instance() -> bool {
    windows_platform::acquire_single_instance()
}

pub fn launch_at_login_enabled() -> bool {
    #[cfg(target_os = "macos")]
    {
        use smappservice_rs::{AppService, ServiceStatus, ServiceType};

        return matches!(
            AppService::new(ServiceType::MainApp).status(),
            ServiceStatus::Enabled | ServiceStatus::RequiresApproval
        );
    }

    #[cfg(target_os = "windows")]
    {
        return windows_platform::launch_at_login_enabled();
    }

    #[cfg(not(any(target_os = "macos", target_os = "windows")))]
    false
}

pub fn set_launch_at_login(enabled: bool) -> Result<(), String> {
    #[cfg(target_os = "macos")]
    {
        use smappservice_rs::{AppService, ServiceStatus, ServiceType};

        let service = AppService::new(ServiceType::MainApp);
        let status = service.status();
        if enabled {
            if status == ServiceStatus::Enabled {
                return Ok(());
            }
            if status == ServiceStatus::RequiresApproval {
                AppService::open_system_settings_login_items();
                return Ok(());
            }
            service.register().map_err(|error| error.to_string())?;
            if service.status() == ServiceStatus::RequiresApproval {
                AppService::open_system_settings_login_items();
            }
            return Ok(());
        }

        if status == ServiceStatus::NotRegistered || status == ServiceStatus::NotFound {
            return Ok(());
        }
        return service.unregister().map_err(|error| error.to_string());
    }

    #[cfg(target_os = "windows")]
    {
        return windows_platform::set_launch_at_login(enabled);
    }

    #[cfg(not(any(target_os = "macos", target_os = "windows")))]
    {
        let _ = enabled;
        Err("launch at login is unavailable on this platform".into())
    }
}

#[cfg(target_os = "macos")]
fn macos_trigger_shortcut(virtual_key: u16) -> Result<(), String> {
    use std::ffi::c_void;

    #[link(name = "CoreGraphics", kind = "framework")]
    unsafe extern "C" {
        fn CGEventSourceCreate(state_id: u32) -> *mut c_void;
        fn CGEventCreateKeyboardEvent(
            source: *mut c_void,
            virtual_key: u16,
            key_down: bool,
        ) -> *mut c_void;
        fn CGEventSetFlags(event: *mut c_void, flags: u64);
        fn CGEventPost(tap: u32, event: *mut c_void);
        fn CGPreflightPostEventAccess() -> bool;
        fn CGRequestPostEventAccess() -> bool;
    }
    #[link(name = "CoreFoundation", kind = "framework")]
    unsafe extern "C" {
        fn CFRelease(value: *const c_void);
    }

    const COMMAND_FLAG: u64 = 1 << 20;
    const SESSION_EVENT_TAP: u32 = 1;

    unsafe {
        if !CGPreflightPostEventAccess() && !CGRequestPostEventAccess() {
            return Err("accessibility permission is required to send keyboard input".into());
        }
        let source = CGEventSourceCreate(0);
        if source.is_null() {
            return Err("could not create keyboard event source".into());
        }
        let events = [
            CGEventCreateKeyboardEvent(source, virtual_key, true),
            CGEventCreateKeyboardEvent(source, virtual_key, false),
        ];
        if events.iter().any(|event| event.is_null()) {
            for event in events.into_iter().filter(|event| !event.is_null()) {
                CFRelease(event);
            }
            CFRelease(source);
            return Err("could not create keyboard shortcut events".into());
        }
        CGEventSetFlags(events[0], COMMAND_FLAG | 0x8);
        CGEventSetFlags(events[1], COMMAND_FLAG | 0x8);
        for event in events {
            CGEventPost(SESSION_EVENT_TAP, event);
            CFRelease(event);
        }
        CFRelease(source);
    }
    Ok(())
}

#[cfg(target_os = "windows")]
mod windows_platform {
    use std::{
        ffi::c_void,
        io::Cursor,
        os::windows::{ffi::OsStrExt, process::CommandExt},
        path::{Path, PathBuf},
        process::Command,
        sync::OnceLock,
    };

    use gpui_kit::{Image, ImageFormat};
    use image::ImageDecoder as _;
    use raw_window_handle::{HasWindowHandle, RawWindowHandle};
    use windows::{
        Win32::{
            Foundation::{CloseHandle, ERROR_ALREADY_EXISTS, GetLastError, RECT},
            System::Threading::CreateMutexW,
        },
        core::w,
    };
    use windows_sys::Win32::{
        Foundation::{LPARAM, LRESULT, POINT, WPARAM},
        System::LibraryLoader::GetModuleHandleW,
        UI::{
            Shell::{
                DefSubclassProc, NIF_ICON, NIF_MESSAGE, NIF_TIP, NIM_ADD, NIM_DELETE,
                NIM_SETVERSION, NIN_SELECT, NOTIFYICON_VERSION_4, NOTIFYICONDATAW,
                RemoveWindowSubclass, SetWindowSubclass, Shell_NotifyIconW,
            },
            WindowsAndMessaging::{
                AppendMenuW, CreatePopupMenu, DestroyMenu, GetClassLongPtrW, GetCursorPos,
                GetSystemMetrics, HWND_TOPMOST, ICON_SMALL2, IDI_APPLICATION, IMAGE_ICON,
                LR_SHARED, LoadIconW, LoadImageW, MF_STRING, PostMessageW, RegisterWindowMessageW,
                SM_CXSMICON, SM_CYSMICON, SWP_NOACTIVATE, SWP_NOMOVE, SWP_NOSIZE, SendMessageW,
                SetWindowPos, TPM_RETURNCMD, TPM_RIGHTBUTTON, TrackPopupMenu, WM_APP, WM_CLOSE,
                WM_CONTEXTMENU, WM_GETICON, WM_LBUTTONUP, WM_NCDESTROY, WM_NULL, WM_RBUTTONUP,
                WM_SIZING, WMSZ_BOTTOM, WMSZ_BOTTOMLEFT, WMSZ_BOTTOMRIGHT, WMSZ_LEFT, WMSZ_RIGHT,
                WMSZ_TOP, WMSZ_TOPLEFT, WMSZ_TOPRIGHT,
            },
        },
    };

    use super::ApplicationTarget;

    type Hwnd = *mut c_void;

    const CF_DIB: u32 = 8;
    const CF_HDROP: u32 = 15;
    const RUN_KEY: &str = r"Software\Microsoft\Windows\CurrentVersion\Run";
    const RUN_VALUE: &str = "Jump1";

    static SINGLE_INSTANCE_MUTEX: OnceLock<isize> = OnceLock::new();

    pub(super) fn acquire_single_instance() -> bool {
        let Ok(mutex) =
            (unsafe { CreateMutexW(None, false, w!("Local\\JCLee777.Jump1.SingleInstance")) })
        else {
            return false;
        };
        let already_exists = unsafe { GetLastError() } == ERROR_ALREADY_EXISTS;
        if already_exists {
            let _ = unsafe { CloseHandle(mutex) };
            return false;
        }

        if SINGLE_INSTANCE_MUTEX.set(mutex.0 as isize).is_err() {
            let _ = unsafe { CloseHandle(mutex) };
            return false;
        }
        true
    }

    pub(super) fn launch_at_login_enabled() -> bool {
        windows_registry::CURRENT_USER
            .open(RUN_KEY)
            .ok()
            .and_then(|key| key.get_string(RUN_VALUE).ok())
            .is_some_and(|command| !command.is_empty())
    }

    pub(super) fn set_launch_at_login(enabled: bool) -> Result<(), String> {
        let key = windows_registry::CURRENT_USER
            .create(RUN_KEY)
            .map_err(|error| format!("could not open the Windows login startup key: {error}"))?;

        if enabled {
            let executable = std::env::current_exe()
                .map_err(|error| format!("could not locate the Jump1 executable: {error}"))?;
            let command = format!("\"{}\" --background", executable.display());
            key.set_string(RUN_VALUE, command)
                .map_err(|error| format!("could not enable Windows login startup: {error}"))
        } else {
            if key.get_string(RUN_VALUE).is_err() {
                return Ok(());
            }
            key.remove_value(RUN_VALUE)
                .map_err(|error| format!("could not disable Windows login startup: {error}"))
        }
    }
    const GMEM_MOVEABLE: u32 = 0x0002;
    const GMEM_ZEROINIT: u32 = 0x0040;
    const MAX_DIB_BYTES: usize = 256 * 1024 * 1024;
    const CREATE_NO_WINDOW: u32 = 0x08000000;
    const SW_HIDE: i32 = 0;
    const SW_SHOW: i32 = 5;
    const SW_RESTORE: i32 = 9;
    const TRAY_ICON_ID: u32 = 1;
    const TRAY_CALLBACK_MESSAGE: u32 = WM_APP + 0x171;
    const TRAY_EXIT_COMMAND: usize = 1;
    const TRAY_SUBCLASS_ID: usize = 0x4A_55_4D_50;
    const ASPECT_RATIO_SUBCLASS_ID: usize = TRAY_SUBCLASS_ID + 1;
    const NIN_KEYSELECT_MESSAGE: u32 = NIN_SELECT + 1;
    static TASKBAR_CREATED_MESSAGE: OnceLock<u32> = OnceLock::new();

    #[repr(C)]
    struct DropFiles {
        p_files: u32,
        point_x: i32,
        point_y: i32,
        f_non_client: i32,
        f_wide: i32,
    }

    #[link(name = "user32")]
    unsafe extern "system" {
        fn GetForegroundWindow() -> Hwnd;
        fn GetWindowThreadProcessId(hwnd: Hwnd, process_id: *mut u32) -> u32;
        fn IsWindow(hwnd: Hwnd) -> i32;
        fn IsIconic(hwnd: Hwnd) -> i32;
        fn IsWindowVisible(hwnd: Hwnd) -> i32;
        fn ShowWindow(hwnd: Hwnd, command: i32) -> i32;
        fn SetForegroundWindow(hwnd: Hwnd) -> i32;
        fn BringWindowToTop(hwnd: Hwnd) -> i32;
        fn OpenClipboard(hwnd: Hwnd) -> i32;
        fn EmptyClipboard() -> i32;
        fn CloseClipboard() -> i32;
        fn SetClipboardData(format: u32, memory: Hwnd) -> Hwnd;
    }

    #[link(name = "kernel32")]
    unsafe extern "system" {
        fn GlobalAlloc(flags: u32, bytes: usize) -> Hwnd;
        fn GlobalLock(memory: Hwnd) -> Hwnd;
        fn GlobalUnlock(memory: Hwnd) -> i32;
        fn GlobalFree(memory: Hwnd) -> Hwnd;
    }

    pub(super) fn frontmost_application() -> Option<ApplicationTarget> {
        let hwnd = unsafe { GetForegroundWindow() };
        if hwnd.is_null() {
            return None;
        }

        let mut process_id = 0;
        unsafe { GetWindowThreadProcessId(hwnd, &mut process_id) };
        if process_id == 0 || process_id == std::process::id() {
            return None;
        }

        Some(ApplicationTarget {
            process_id: i32::try_from(process_id).ok()?,
            window: hwnd as isize,
        })
    }

    pub(super) fn activate_application(target: ApplicationTarget) -> Result<(), String> {
        let hwnd = target.window as Hwnd;
        if hwnd.is_null() || unsafe { IsWindow(hwnd) } == 0 {
            return Err("the previous application window no longer exists".into());
        }

        let mut process_id = 0;
        unsafe { GetWindowThreadProcessId(hwnd, &mut process_id) };
        if i32::try_from(process_id).ok() != Some(target.process_id) {
            return Err("the previous application window has changed owners".into());
        }

        unsafe {
            if IsIconic(hwnd) != 0 {
                ShowWindow(hwnd, SW_RESTORE);
            }
            if SetForegroundWindow(hwnd) == 0 && GetForegroundWindow() != hwnd {
                return Err(format!(
                    "Windows refused to activate application process {}",
                    target.process_id
                ));
            }
        }
        Ok(())
    }

    pub(super) fn install_tray_icon(window: &gpui_kit::Window) {
        let Some(hwnd) = window_hwnd(window) else {
            return;
        };
        if unsafe { SetWindowSubclass(hwnd, Some(tray_window_proc), TRAY_SUBCLASS_ID, 0) } == 0 {
            return;
        }

        let mut tray = tray_icon_data(hwnd);
        let added = unsafe { Shell_NotifyIconW(NIM_ADD, &tray) } != 0;
        if !added {
            unsafe { RemoveWindowSubclass(hwnd, Some(tray_window_proc), TRAY_SUBCLASS_ID) };
            return;
        }

        tray.Anonymous.uVersion = NOTIFYICON_VERSION_4;
        unsafe { Shell_NotifyIconW(NIM_SETVERSION, &tray) };
    }

    fn tray_icon_data(hwnd: Hwnd) -> NOTIFYICONDATAW {
        let mut data = NOTIFYICONDATAW {
            cbSize: std::mem::size_of::<NOTIFYICONDATAW>() as u32,
            hWnd: hwnd,
            uID: TRAY_ICON_ID,
            uFlags: NIF_ICON | NIF_MESSAGE | NIF_TIP,
            uCallbackMessage: TRAY_CALLBACK_MESSAGE,
            hIcon: tray_icon(hwnd),
            ..Default::default()
        };
        let tooltip: Vec<u16> = "Jump1".encode_utf16().chain(Some(0)).collect();
        data.szTip[..tooltip.len()].copy_from_slice(&tooltip);
        data
    }

    fn tray_icon(hwnd: Hwnd) -> windows_sys::Win32::UI::WindowsAndMessaging::HICON {
        let app_icon = unsafe {
            LoadImageW(
                GetModuleHandleW(std::ptr::null()),
                1 as *const u16,
                IMAGE_ICON,
                GetSystemMetrics(SM_CXSMICON),
                GetSystemMetrics(SM_CYSMICON),
                LR_SHARED,
            ) as windows_sys::Win32::UI::WindowsAndMessaging::HICON
        };
        if !app_icon.is_null() {
            return app_icon;
        }

        let window_icon = unsafe {
            SendMessageW(hwnd, WM_GETICON, ICON_SMALL2 as WPARAM, 0)
                as windows_sys::Win32::UI::WindowsAndMessaging::HICON
        };
        if !window_icon.is_null() {
            return window_icon;
        }

        let class_icon = unsafe {
            GetClassLongPtrW(
                hwnd,
                windows_sys::Win32::UI::WindowsAndMessaging::GCLP_HICONSM,
            ) as windows_sys::Win32::UI::WindowsAndMessaging::HICON
        };
        if !class_icon.is_null() {
            return class_icon;
        }

        unsafe { LoadIconW(std::ptr::null_mut(), IDI_APPLICATION) }
    }

    unsafe extern "system" fn tray_window_proc(
        hwnd: Hwnd,
        message: u32,
        wparam: WPARAM,
        lparam: LPARAM,
        _subclass_id: usize,
        _reference_data: usize,
    ) -> LRESULT {
        if message == TRAY_CALLBACK_MESSAGE {
            // With NOTIFYICON_VERSION_4, LOWORD(lParam) is the event and
            // HIWORD(lParam) is the notification icon ID.
            match (lparam as u32) & 0xFFFF {
                NIN_SELECT | NIN_KEYSELECT_MESSAGE | WM_LBUTTONUP => {
                    let already_visible =
                        unsafe { IsWindowVisible(hwnd) != 0 && IsIconic(hwnd) == 0 };
                    if !already_visible {
                        unsafe {
                            ShowWindow(hwnd, SW_SHOW);
                            ShowWindow(hwnd, SW_RESTORE);
                            BringWindowToTop(hwnd);
                            SetForegroundWindow(hwnd);
                        }
                    }
                    return 0;
                }
                WM_CONTEXTMENU | WM_RBUTTONUP => {
                    show_tray_context_menu(hwnd);
                    return 0;
                }
                _ => return 0,
            }
        }

        let taskbar_created = *TASKBAR_CREATED_MESSAGE.get_or_init(|| {
            let name: Vec<u16> = "TaskbarCreated".encode_utf16().chain(Some(0)).collect();
            unsafe { RegisterWindowMessageW(name.as_ptr()) }
        });
        if taskbar_created != 0 && message == taskbar_created {
            let tray = tray_icon_data(hwnd);
            unsafe {
                Shell_NotifyIconW(NIM_ADD, &tray);
                Shell_NotifyIconW(NIM_SETVERSION, &tray);
            }
        }

        if message == WM_NCDESTROY {
            let tray = tray_icon_data(hwnd);
            unsafe {
                Shell_NotifyIconW(NIM_DELETE, &tray);
                RemoveWindowSubclass(hwnd, Some(tray_window_proc), TRAY_SUBCLASS_ID);
            }
        }

        unsafe { DefSubclassProc(hwnd, message, wparam, lparam) }
    }

    fn show_tray_context_menu(hwnd: Hwnd) {
        let menu = unsafe { CreatePopupMenu() };
        if menu.is_null() {
            return;
        }

        let exit_label: Vec<u16> = "退出 Jump1".encode_utf16().chain(Some(0)).collect();
        unsafe { AppendMenuW(menu, MF_STRING, TRAY_EXIT_COMMAND, exit_label.as_ptr()) };

        let mut cursor = POINT { x: 0, y: 0 };
        let selected = if unsafe { GetCursorPos(&mut cursor) } != 0 {
            unsafe { SetForegroundWindow(hwnd) };
            unsafe {
                TrackPopupMenu(
                    menu,
                    TPM_RETURNCMD | TPM_RIGHTBUTTON,
                    cursor.x,
                    cursor.y,
                    0,
                    hwnd,
                    std::ptr::null(),
                )
            }
        } else {
            0
        };

        unsafe {
            PostMessageW(hwnd, WM_NULL, 0, 0);
            DestroyMenu(menu);
            if selected as usize == TRAY_EXIT_COMMAND {
                PostMessageW(hwnd, WM_CLOSE, 0, 0);
            }
        }
    }

    pub(super) fn is_panel_visible(window: &gpui_kit::Window) -> bool {
        window_hwnd(window)
            .is_some_and(|hwnd| unsafe { IsWindowVisible(hwnd) != 0 && IsIconic(hwnd) == 0 })
    }

    pub(super) fn hide_panel_window(window: &gpui_kit::Window) {
        if let Some(hwnd) = window_hwnd(window) {
            unsafe { ShowWindow(hwnd, SW_HIDE) };
        }
    }

    pub(super) fn show_panel_window(window: &gpui_kit::Window) {
        if let Some(hwnd) = window_hwnd(window) {
            unsafe { ShowWindow(hwnd, SW_RESTORE) };
        }
    }

    pub(super) fn set_window_always_on_top(window: &gpui_kit::Window) {
        if let Some(hwnd) = window_hwnd(window) {
            unsafe {
                SetWindowPos(
                    hwnd,
                    HWND_TOPMOST,
                    0,
                    0,
                    0,
                    0,
                    SWP_NOACTIVATE | SWP_NOMOVE | SWP_NOSIZE,
                );
            }
        }
    }

    pub(super) fn set_window_aspect_ratio(window: &gpui_kit::Window, aspect_ratio: f32) {
        let Some(hwnd) = window_hwnd(window) else {
            return;
        };
        let reference_data = aspect_ratio.to_bits() as usize;
        unsafe {
            SetWindowSubclass(
                hwnd,
                Some(aspect_ratio_window_proc),
                ASPECT_RATIO_SUBCLASS_ID,
                reference_data,
            );
        }
    }

    unsafe extern "system" fn aspect_ratio_window_proc(
        hwnd: Hwnd,
        message: u32,
        wparam: WPARAM,
        lparam: LPARAM,
        _subclass_id: usize,
        reference_data: usize,
    ) -> LRESULT {
        if message == WM_SIZING && lparam != 0 {
            let aspect_ratio = f32::from_bits(reference_data as u32);
            if aspect_ratio.is_finite() && aspect_ratio > 0. {
                let rect = unsafe { &mut *(lparam as *mut RECT) };
                constrain_resize_rect(rect, wparam as u32, aspect_ratio);
            }
        }
        if message == WM_NCDESTROY {
            unsafe {
                RemoveWindowSubclass(
                    hwnd,
                    Some(aspect_ratio_window_proc),
                    ASPECT_RATIO_SUBCLASS_ID,
                );
            }
        }
        unsafe { DefSubclassProc(hwnd, message, wparam, lparam) }
    }

    fn constrain_resize_rect(rect: &mut RECT, edge: u32, aspect_ratio: f32) {
        let width = (rect.right - rect.left).max(1);
        let height = (rect.bottom - rect.top).max(1);
        if edge == WMSZ_LEFT || edge == WMSZ_RIGHT {
            let height = ((width as f32 / aspect_ratio).round() as i32).max(1);
            let center_y = (rect.top + rect.bottom) / 2;
            rect.top = center_y - height / 2;
            rect.bottom = rect.top + height;
            if edge == WMSZ_LEFT {
                rect.left = rect.right - width;
            } else {
                rect.right = rect.left + width;
            }
            return;
        }
        if edge == WMSZ_TOP || edge == WMSZ_BOTTOM {
            let width = ((height as f32 * aspect_ratio).round() as i32).max(1);
            let center_x = (rect.left + rect.right) / 2;
            rect.left = center_x - width / 2;
            rect.right = rect.left + width;
            if edge == WMSZ_TOP {
                rect.top = rect.bottom - height;
            } else {
                rect.bottom = rect.top + height;
            }
            return;
        }

        if !matches!(
            edge,
            WMSZ_TOPLEFT | WMSZ_TOPRIGHT | WMSZ_BOTTOMLEFT | WMSZ_BOTTOMRIGHT
        ) {
            return;
        }
        let ratio = f64::from(aspect_ratio);
        let height =
            ((ratio * f64::from(width) + f64::from(height)) / (ratio * ratio + 1.0)).round() as i32;
        let width = ((height as f32 * aspect_ratio).round() as i32).max(1);
        let height = height.max(1);
        if matches!(edge, WMSZ_TOPLEFT | WMSZ_BOTTOMLEFT) {
            rect.left = rect.right - width;
        } else {
            rect.right = rect.left + width;
        }
        if matches!(edge, WMSZ_TOPLEFT | WMSZ_TOPRIGHT) {
            rect.top = rect.bottom - height;
        } else {
            rect.bottom = rect.top + height;
        }
    }

    pub(super) fn launch_shortcut(path: &Path) -> Result<(), String> {
        if path
            .to_string_lossy()
            .to_ascii_lowercase()
            .starts_with("shell:appsfolder\\")
        {
            let explorer = std::env::var_os("SystemRoot")
                .map(|root| PathBuf::from(root).join("explorer.exe"))
                .unwrap_or_else(|| PathBuf::from("explorer.exe"));
            return Command::new(explorer)
                .arg(path)
                .creation_flags(CREATE_NO_WINDOW)
                .spawn()
                .map(|_| ())
                .map_err(|error| {
                    format!(
                        "Windows could not launch AppsFolder entry {}: {error}",
                        path.display()
                    )
                });
        }

        Command::new("cmd.exe")
            .creation_flags(CREATE_NO_WINDOW)
            .args(["/C", "start", ""])
            .arg(path)
            .spawn()
            .map(|_| ())
            .map_err(|error| {
                format!(
                    "Windows could not launch shortcut {}: {error}",
                    path.display()
                )
            })
    }

    pub(super) fn write_file_paths_to_clipboard(
        window: &gpui_kit::Window,
        paths: &[PathBuf],
    ) -> Result<(), String> {
        if paths.is_empty() {
            return Err("the file clipboard item contains no paths".into());
        }
        let hwnd = window_hwnd(window)
            .ok_or_else(|| "could not access the Jump1 window handle".to_string())?;

        let mut file_names = Vec::new();
        for path in paths {
            file_names.extend(path.as_os_str().encode_wide());
            file_names.push(0);
        }
        file_names.push(0);

        let header = DropFiles {
            p_files: std::mem::size_of::<DropFiles>() as u32,
            point_x: 0,
            point_y: 0,
            f_non_client: 0,
            f_wide: 1,
        };
        let header_size = std::mem::size_of::<DropFiles>();
        let file_names_size = file_names
            .len()
            .checked_mul(std::mem::size_of::<u16>())
            .ok_or_else(|| "file clipboard data is too large".to_string())?;
        let allocation_size = header_size
            .checked_add(file_names_size)
            .ok_or_else(|| "file clipboard data is too large".to_string())?;
        let memory = unsafe { GlobalAlloc(GMEM_MOVEABLE | GMEM_ZEROINIT, allocation_size) };
        if memory.is_null() {
            return Err(last_error("could not allocate file clipboard data"));
        }

        let locked = unsafe { GlobalLock(memory) };
        if locked.is_null() {
            let error = last_error("could not lock file clipboard data");
            unsafe { GlobalFree(memory) };
            return Err(error);
        }
        unsafe {
            std::ptr::copy_nonoverlapping(
                (&header as *const DropFiles).cast::<u8>(),
                locked.cast::<u8>(),
                header_size,
            );
            std::ptr::copy_nonoverlapping(
                file_names.as_ptr().cast::<u8>(),
                locked.cast::<u8>().add(header_size),
                file_names_size,
            );
            GlobalUnlock(memory);
        }

        if unsafe { OpenClipboard(hwnd) } == 0 {
            let error = last_error("could not open the Windows clipboard");
            unsafe { GlobalFree(memory) };
            return Err(error);
        }

        let result = if unsafe { EmptyClipboard() } == 0 {
            Err(last_error("could not clear the Windows clipboard"))
        } else if unsafe { SetClipboardData(CF_HDROP, memory) }.is_null() {
            Err(last_error(
                "could not write file paths to the Windows clipboard",
            ))
        } else {
            Ok(())
        };
        unsafe { CloseClipboard() };

        if result.is_err() {
            unsafe { GlobalFree(memory) };
        }
        result
    }

    pub(super) fn write_image_to_clipboard(
        window: &gpui_kit::Window,
        image: &Image,
    ) -> Result<(), String> {
        let dib = encode_image_as_dib(image)?;
        let hwnd = window_hwnd(window)
            .ok_or_else(|| "could not access the Jump1 window handle".to_string())?;
        let memory = unsafe { GlobalAlloc(GMEM_MOVEABLE | GMEM_ZEROINIT, dib.len()) };
        if memory.is_null() {
            return Err(last_error("could not allocate bitmap clipboard data"));
        }

        let locked = unsafe { GlobalLock(memory) };
        if locked.is_null() {
            let error = last_error("could not lock bitmap clipboard data");
            unsafe { GlobalFree(memory) };
            return Err(error);
        }
        unsafe {
            std::ptr::copy_nonoverlapping(dib.as_ptr(), locked.cast::<u8>(), dib.len());
            GlobalUnlock(memory);
        }

        if unsafe { OpenClipboard(hwnd) } == 0 {
            let error = last_error("could not open the Windows clipboard");
            unsafe { GlobalFree(memory) };
            return Err(error);
        }

        // GPUI already wrote the original image format. Add CF_DIB so applications
        // that only accept the standard Windows bitmap format can paste it too.
        let result = if unsafe { SetClipboardData(CF_DIB, memory) }.is_null() {
            Err(last_error(
                "could not add a bitmap to the Windows clipboard",
            ))
        } else {
            Ok(())
        };
        unsafe { CloseClipboard() };

        if result.is_err() {
            unsafe { GlobalFree(memory) };
        }
        result
    }

    fn encode_image_as_dib(image: &Image) -> Result<Vec<u8>, String> {
        let format = match image.format {
            ImageFormat::Png => image::ImageFormat::Png,
            ImageFormat::Jpeg => image::ImageFormat::Jpeg,
            ImageFormat::Webp => image::ImageFormat::WebP,
            ImageFormat::Gif => image::ImageFormat::Gif,
            ImageFormat::Bmp => image::ImageFormat::Bmp,
            ImageFormat::Tiff => image::ImageFormat::Tiff,
            ImageFormat::Ico => image::ImageFormat::Ico,
            ImageFormat::Pnm => image::ImageFormat::Pnm,
            ImageFormat::Svg => return Err("SVG images cannot be written as CF_DIB".into()),
        };
        let mut decoder = image::ImageReader::with_format(Cursor::new(image.bytes()), format)
            .into_decoder()
            .map_err(|error| format!("could not decode clipboard image: {error}"))?;
        let (width, height) = decoder.dimensions();
        let _ = dib_layout(width, height)?;

        let orientation = decoder
            .orientation()
            .map_err(|error| format!("could not read clipboard image orientation: {error}"))?;
        let mut decoded = image::DynamicImage::from_decoder(decoder)
            .map_err(|error| format!("could not decode clipboard image: {error}"))?;
        decoded.apply_orientation(orientation);
        let rgb = decoded.to_rgb8();
        let width = rgb.width();
        let height = rgb.height();
        let (row_bytes, pixel_bytes, dib_size) = dib_layout(width, height)?;

        // CF_DIB stores a BITMAPINFOHEADER followed by bottom-up, padded BGR rows.
        let mut dib = vec![0_u8; dib_size];
        dib[0..4].copy_from_slice(&40_u32.to_le_bytes());
        dib[4..8].copy_from_slice(&(width as i32).to_le_bytes());
        dib[8..12].copy_from_slice(&(height as i32).to_le_bytes());
        dib[12..14].copy_from_slice(&1_u16.to_le_bytes());
        dib[14..16].copy_from_slice(&24_u16.to_le_bytes());
        dib[16..20].copy_from_slice(&0_u32.to_le_bytes()); // BI_RGB
        dib[20..24].copy_from_slice(&(pixel_bytes as u32).to_le_bytes());

        let source = rgb.as_raw();
        for source_y in 0..height as usize {
            let target_y = height as usize - source_y - 1;
            let source_start = source_y * width as usize * 3;
            let target_start = 40 + target_y * row_bytes;
            for x in 0..width as usize {
                let source_pixel = source_start + x * 3;
                let target_pixel = target_start + x * 3;
                dib[target_pixel] = source[source_pixel + 2];
                dib[target_pixel + 1] = source[source_pixel + 1];
                dib[target_pixel + 2] = source[source_pixel];
            }
        }
        Ok(dib)
    }

    fn dib_layout(width: u32, height: u32) -> Result<(usize, usize, usize), String> {
        if width == 0 || height == 0 || width > i32::MAX as u32 || height > i32::MAX as u32 {
            return Err("clipboard image dimensions are not supported by Windows".into());
        }

        let _decoded_bytes = (width as usize)
            .checked_mul(height as usize)
            .and_then(|pixels| pixels.checked_mul(4))
            .filter(|bytes| *bytes <= MAX_DIB_BYTES)
            .ok_or_else(|| "clipboard image dimensions are too large".to_string())?;
        let row_bytes = (width as usize)
            .checked_mul(3)
            .and_then(|value| value.checked_add(3))
            .map(|value| value & !3)
            .ok_or_else(|| "clipboard image dimensions are too large".to_string())?;
        let pixel_bytes = row_bytes
            .checked_mul(height as usize)
            .ok_or_else(|| "clipboard image dimensions are too large".to_string())?;
        let dib_size = 40_usize
            .checked_add(pixel_bytes)
            .filter(|size| *size <= MAX_DIB_BYTES && *size <= u32::MAX as usize)
            .ok_or_else(|| {
                "clipboard image is too large for the Windows bitmap format".to_string()
            })?;
        Ok((row_bytes, pixel_bytes, dib_size))
    }

    fn window_hwnd(window: &gpui_kit::Window) -> Option<Hwnd> {
        let handle = HasWindowHandle::window_handle(window).ok()?;
        match handle.as_raw() {
            RawWindowHandle::Win32(handle) => Some(handle.hwnd.get() as Hwnd),
            _ => None,
        }
    }

    fn last_error(action: &str) -> String {
        format!("{action}: {}", std::io::Error::last_os_error())
    }
}

#[cfg(target_os = "windows")]
fn windows_trigger_shortcut(key: u8) -> Result<(), String> {
    #[link(name = "user32")]
    unsafe extern "system" {
        fn keybd_event(virtual_key: u8, scan_code: u8, flags: u32, extra_info: usize);
    }

    const CONTROL: u8 = 0x11;
    const KEY_UP: u32 = 0x0002;

    unsafe {
        keybd_event(CONTROL, 0, 0, 0);
        keybd_event(key, 0, 0, 0);
        keybd_event(key, 0, KEY_UP, 0);
        keybd_event(CONTROL, 0, KEY_UP, 0);
    }
    Ok(())
}

#[cfg(target_os = "macos")]
fn push_macos_app_bundle(path: PathBuf, apps: &mut Vec<ApplicationEntry>) {
    if path.exists() && path.extension().is_some_and(|extension| extension == "app") {
        let (name, aliases) = macos_app_names(&path);
        let icon_path = macos_app_icon(&path);
        apps.push(application_entry(name, aliases, path, icon_path));
    }
}

#[cfg(target_os = "macos")]
fn scan_macos_apps(root: &Path, depth: usize, apps: &mut Vec<ApplicationEntry>) {
    let Ok(entries) = fs::read_dir(root) else {
        return;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        if path.extension().is_some_and(|extension| extension == "app") {
            push_macos_app_bundle(path, apps);
        } else if depth > 0 && path.is_dir() {
            scan_macos_apps(&path, depth - 1, apps);
        }
    }
}

#[cfg(target_os = "linux")]
fn scan_linux_apps(root: &Path, apps: &mut Vec<ApplicationEntry>) {
    let Ok(entries) = fs::read_dir(root) else {
        return;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        if path
            .extension()
            .is_none_or(|extension| extension != "desktop")
        {
            continue;
        }
        let Ok(content) = fs::read_to_string(&path) else {
            continue;
        };
        if content
            .lines()
            .any(|line| line == "Hidden=true" || line == "NoDisplay=true")
        {
            continue;
        }
        if let Some(fallback_name) = content.lines().find_map(|line| line.strip_prefix("Name=")) {
            let localized_names: Vec<_> = content
                .lines()
                .filter_map(|line| {
                    let (key, value) = line.split_once('=')?;
                    let locale = key.strip_prefix("Name[")?.strip_suffix(']')?;
                    (is_chinese_locale(locale) && !value.trim().is_empty())
                        .then_some((locale, value))
                })
                .collect();
            let preferred_name = [
                "zh_CN",
                "zh_CN.UTF-8",
                "zh-Hans",
                "zh_Hans",
                "zh_TW",
                "zh-Hant",
                "zh_Hant",
                "zh-HK",
                "zh_HK",
                "zh",
            ]
            .into_iter()
            .find_map(|preferred| {
                localized_names
                    .iter()
                    .find(|(locale, _)| *locale == preferred)
                    .map(|(_, name)| *name)
            });
            let name = preferred_name.unwrap_or(fallback_name).to_owned();
            let mut aliases = Vec::new();
            for alias in
                std::iter::once(fallback_name).chain(localized_names.iter().map(|(_, name)| *name))
            {
                if alias != name && !aliases.iter().any(|existing| existing == alias) {
                    aliases.push(alias.to_owned());
                }
            }
            let icon_path = content
                .lines()
                .find_map(|line| line.strip_prefix("Icon="))
                .and_then(resolve_linux_icon);
            apps.push(application_entry(name, aliases, path, icon_path));
        }
    }
}

#[cfg(target_os = "linux")]
fn is_chinese_locale(locale: &str) -> bool {
    locale == "zh"
        || locale.starts_with("zh_")
        || locale.starts_with("zh-")
        || locale.starts_with("zh@")
}

#[cfg(target_os = "windows")]
fn scan_windows_shortcuts(
    root: &Path,
    depth: usize,
    jumbo_icon_list: Option<&windows::Win32::UI::Controls::IImageList>,
    apps: &mut Vec<ApplicationEntry>,
) {
    let Ok(entries) = fs::read_dir(root) else {
        return;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        if path
            .extension()
            .is_some_and(|extension| extension.eq_ignore_ascii_case("lnk"))
        {
            let name = path
                .file_stem()
                .unwrap_or_default()
                .to_string_lossy()
                .into_owned();
            if is_windows_excluded_shortcut(&name) {
                continue;
            }
            let icon_path = windows_shortcut_icon(&path, jumbo_icon_list);
            apps.push(application_entry(name, Vec::new(), path, icon_path));
        } else if depth > 0 && path.is_dir() {
            scan_windows_shortcuts(&path, depth - 1, jumbo_icon_list, apps);
        }
    }
}

#[cfg(target_os = "windows")]
#[derive(serde::Deserialize)]
struct WindowsStartApp {
    name: String,
    app_id: String,
}

#[cfg(target_os = "windows")]
fn scan_windows_start_apps(
    apps: &mut Vec<ApplicationEntry>,
    jumbo_icon_list: Option<&windows::Win32::UI::Controls::IImageList>,
) {
    use std::os::windows::process::CommandExt;

    let Some(system_root) = std::env::var_os("SystemRoot").map(PathBuf::from) else {
        return;
    };
    let powershell = system_root.join("System32/WindowsPowerShell/v1.0/powershell.exe");
    if !powershell.is_file() {
        return;
    }

    // Get-StartApps provides the app identities; AppsFolder resolves their
    // display names and icons. Existing Start Menu shortcuts remain preferred
    // when they already provide a launch target for the same app name.
    let script = "$ErrorActionPreference = 'Stop'; $OutputEncoding = [System.Text.UTF8Encoding]::new($false); [Console]::OutputEncoding = $OutputEncoding; $apps = @(Get-StartApps | ForEach-Object { [pscustomobject]@{ name = $_.Name; app_id = $_.AppID } }); ConvertTo-Json -InputObject $apps -Compress";
    let Ok(output) = Command::new(powershell)
        .args([
            "-NoLogo",
            "-NoProfile",
            "-NonInteractive",
            "-Command",
            script,
        ])
        .creation_flags(0x08000000)
        .output()
    else {
        return;
    };
    if !output.status.success() {
        return;
    }
    let Ok(start_apps) = serde_json::from_slice::<Vec<WindowsStartApp>>(&output.stdout) else {
        return;
    };

    for start_app in start_apps {
        let name = start_app.name.trim();
        let app_id = start_app.app_id.trim();
        if name.is_empty()
            || app_id.is_empty()
            || is_windows_excluded_shortcut(name)
            || apps
                .iter()
                .any(|app| text_search::normalize(&app.name) == text_search::normalize(name))
        {
            continue;
        }

        let parsing_name = PathBuf::from(format!("shell:AppsFolder\\{app_id}"));
        let icon_path = windows_start_app_icon(app_id, jumbo_icon_list);
        apps.push(application_entry(
            name.to_owned(),
            Vec::new(),
            parsing_name,
            icon_path,
        ));
    }
}

#[cfg(target_os = "windows")]
fn append_windows_system_apps(
    apps: &mut Vec<ApplicationEntry>,
    jumbo_icon_list: Option<&windows::Win32::UI::Controls::IImageList>,
) {
    let Some(windows_dir) = std::env::var_os("SystemRoot").map(PathBuf::from) else {
        return;
    };
    let system32 = windows_dir.join("System32");
    let immersive_control_panel = windows_dir
        .join("ImmersiveControlPanel")
        .join("SystemSettings.exe");
    let system_apps: Vec<(&str, &[&str], PathBuf, Option<PathBuf>)> = vec![
        (
            "控制面板",
            &["Control Panel", "control"],
            system32.join("control.exe"),
            None,
        ),
        (
            "任务管理器",
            &["Task Manager", "taskmgr", "进程管理器"],
            system32.join("taskmgr.exe"),
            None,
        ),
        (
            "设置",
            &["Settings", "Windows Settings", "ms-settings"],
            PathBuf::from("ms-settings:"),
            Some(immersive_control_panel),
        ),
        (
            "文件资源管理器",
            &["File Explorer", "Windows Explorer", "explorer"],
            windows_dir.join("explorer.exe"),
            None,
        ),
        (
            "设备管理器",
            &["Device Manager", "devmgmt"],
            system32.join("devmgmt.msc"),
            None,
        ),
        (
            "任务计划程序",
            &["Task Scheduler", "taskschd"],
            system32.join("taskschd.msc"),
            None,
        ),
        (
            "服务",
            &["Services", "Services Manager", "services"],
            system32.join("services.msc"),
            None,
        ),
        (
            "事件查看器",
            &["Event Viewer", "eventvwr"],
            system32.join("eventvwr.msc"),
            None,
        ),
        (
            "磁盘管理",
            &["Disk Management", "diskmgmt"],
            system32.join("diskmgmt.msc"),
            None,
        ),
        (
            "计算机管理",
            &["Computer Management", "compmgmt"],
            system32.join("compmgmt.msc"),
            None,
        ),
        (
            "系统配置",
            &["System Configuration", "msconfig"],
            system32.join("msconfig.exe"),
            None,
        ),
        (
            "系统信息",
            &["System Information", "msinfo32"],
            system32.join("msinfo32.exe"),
            None,
        ),
        (
            "资源监视器",
            &["Resource Monitor", "resmon"],
            system32.join("resmon.exe"),
            None,
        ),
        (
            "性能监视器",
            &["Performance Monitor", "perfmon"],
            system32.join("perfmon.msc"),
            None,
        ),
        (
            "Windows 内存诊断",
            &["Windows Memory Diagnostic", "Memory Diagnostic", "mdsched"],
            system32.join("MdSched.exe"),
            None,
        ),
        (
            "高级安全 Windows Defender 防火墙",
            &["Windows Defender Firewall with Advanced Security", "wf"],
            system32.join("wf.msc"),
            None,
        ),
        (
            "本地安全策略",
            &["Local Security Policy", "secpol"],
            system32.join("secpol.msc"),
            None,
        ),
        (
            "本地组策略编辑器",
            &["Local Group Policy Editor", "Group Policy Editor", "gpedit"],
            system32.join("gpedit.msc"),
            None,
        ),
        (
            "注册表编辑器",
            &["Registry Editor", "regedit", "注册表"],
            windows_dir.join("regedit.exe"),
            None,
        ),
        (
            "字符映射表",
            &["Character Map", "charmap"],
            system32.join("charmap.exe"),
            None,
        ),
        (
            "系统还原",
            &["System Restore", "rstrui"],
            system32.join("rstrui.exe"),
            None,
        ),
        (
            "程序和功能",
            &["Programs and Features", "Add or Remove Programs", "appwiz"],
            system32.join("appwiz.cpl"),
            None,
        ),
        (
            "网络连接",
            &["Network Connections", "ncpa"],
            system32.join("ncpa.cpl"),
            None,
        ),
        (
            "声音设置",
            &["Sound", "Sound Settings", "mmsys"],
            system32.join("mmsys.cpl"),
            None,
        ),
    ];

    for (name, aliases, target, icon_source) in system_apps {
        let is_settings_uri = target
            .as_os_str()
            .to_string_lossy()
            .starts_with("ms-settings:");
        if !is_settings_uri && !target.is_file() {
            continue;
        }

        let matching_app = apps.iter_mut().find(|app| {
            let app_name = text_search::normalize(&app.name);
            text_search::normalize(name) == app_name
                || aliases
                    .iter()
                    .any(|alias| text_search::normalize(alias) == app_name)
        });
        let search_names = std::iter::once(name).chain(aliases.iter().copied());
        let search_terms = text_search::application_terms(search_names);
        if let Some(app) = matching_app {
            for term in search_terms {
                if !app.search_terms.contains(&term) {
                    app.search_terms.push(term);
                }
            }
            continue;
        }

        let icon_source = icon_source.as_deref().unwrap_or(&target);
        let icon_path = windows_shortcut_icon(icon_source, jumbo_icon_list);
        let aliases = aliases.iter().map(|alias| (*alias).to_owned()).collect();
        apps.push(application_entry(
            name.to_owned(),
            aliases,
            target,
            icon_path,
        ));
    }
}

#[cfg(target_os = "windows")]
fn is_windows_excluded_shortcut(name: &str) -> bool {
    let name = name.trim().to_lowercase();
    name.starts_with("uninstall") || name.starts_with("卸载")
}

#[cfg(target_os = "windows")]
struct WindowsComApartment {
    uninitialize: bool,
}

#[cfg(target_os = "windows")]
impl WindowsComApartment {
    fn initialize() -> Option<Self> {
        use windows_sys::Win32::System::Com::{COINIT_APARTMENTTHREADED, CoInitializeEx};

        let result = unsafe { CoInitializeEx(std::ptr::null(), COINIT_APARTMENTTHREADED as u32) };
        if result >= 0 {
            Some(Self { uninitialize: true })
        } else {
            None
        }
    }
}

#[cfg(target_os = "windows")]
impl Drop for WindowsComApartment {
    fn drop(&mut self) {
        if self.uninitialize {
            unsafe { windows_sys::Win32::System::Com::CoUninitialize() };
        }
    }
}

#[cfg(target_os = "windows")]
fn windows_shortcut_icon(
    shortcut: &Path,
    jumbo_icon_list: Option<&windows::Win32::UI::Controls::IImageList>,
) -> Option<PathBuf> {
    use windows_sys::Win32::UI::Shell::{SHFILEINFOW, SHGFI_ICON, SHGFI_LARGEICON, SHGetFileInfoW};

    let metadata = fs::metadata(shortcut).ok()?;
    let modified = match metadata
        .modified()
        .ok()
        .and_then(|time| time.duration_since(UNIX_EPOCH).ok())
    {
        Some(modified) => modified.as_secs(),
        None => return None,
    };
    let mut hasher = DefaultHasher::new();
    shortcut.hash(&mut hasher);
    metadata.len().hash(&mut hasher);
    modified.hash(&mut hasher);
    b"shell-jumbo-icon-v1".hash(&mut hasher);

    let cache_root = PathBuf::from(std::env::var_os("LOCALAPPDATA")?)
        .join("Jump1")
        .join("icons");
    fs::create_dir_all(&cache_root).ok()?;
    let icon_path = cache_root.join(format!("{:016x}.png", hasher.finish()));
    if icon_path.is_file() {
        return Some(icon_path);
    }

    // Windows filesystem APIs accept mixed separators, but SHGetFileInfoW can
    // reject those paths. Normalize separators before passing the path to Shell.
    let shell_path = shortcut.to_string_lossy().replace('/', "\\");
    let shortcut_wide: Vec<u16> = shell_path.encode_utf16().chain(Some(0)).collect();
    let mut file_info = unsafe { std::mem::zeroed::<SHFILEINFOW>() };
    let result = unsafe {
        SHGetFileInfoW(
            shortcut_wide.as_ptr(),
            0,
            &mut file_info,
            std::mem::size_of::<SHFILEINFOW>() as u32,
            windows_sys::Win32::UI::Shell::SHGFI_SYSICONINDEX,
        )
    };
    if result == 0 {
        return None;
    }

    let jumbo_icon = jumbo_icon_list.and_then(|image_list| unsafe {
        image_list
            .GetIcon(
                file_info.iIcon,
                windows::Win32::UI::Controls::ILD_TRANSPARENT.0,
            )
            .ok()
    });
    let icon = if let Some(icon) = jumbo_icon {
        icon.0
    } else {
        let result = unsafe {
            SHGetFileInfoW(
                shortcut_wide.as_ptr(),
                0,
                &mut file_info,
                std::mem::size_of::<SHFILEINFOW>() as u32,
                SHGFI_ICON | SHGFI_LARGEICON,
            )
        };
        if result == 0 || file_info.hIcon.is_null() {
            return None;
        }
        file_info.hIcon
    };

    save_windows_icon(icon, &icon_path)
}

#[cfg(target_os = "windows")]
fn windows_start_app_icon(
    app_id: &str,
    jumbo_icon_list: Option<&windows::Win32::UI::Controls::IImageList>,
) -> Option<PathBuf> {
    use windows_sys::Win32::{
        System::Com::CoTaskMemFree,
        UI::Shell::{
            SHFILEINFOW, SHGFI_ICON, SHGFI_LARGEICON, SHGFI_PIDL, SHGFI_SYSICONINDEX,
            SHGetFileInfoW, SHParseDisplayName,
        },
    };

    let mut hasher = DefaultHasher::new();
    app_id.hash(&mut hasher);
    b"apps-folder-icon-v1".hash(&mut hasher);
    let cache_root = PathBuf::from(std::env::var_os("LOCALAPPDATA")?)
        .join("Jump1")
        .join("icons");
    fs::create_dir_all(&cache_root).ok()?;
    let icon_path = cache_root.join(format!("{:016x}.png", hasher.finish()));
    if icon_path.is_file() {
        return Some(icon_path);
    }

    let parsing_name = format!("shell:AppsFolder\\{app_id}");
    let parsing_name: Vec<u16> = parsing_name.encode_utf16().chain(Some(0)).collect();
    let mut item_id_list = std::ptr::null_mut();
    let mut attributes = 0;
    let result = unsafe {
        SHParseDisplayName(
            parsing_name.as_ptr(),
            std::ptr::null_mut(),
            &mut item_id_list,
            0,
            &mut attributes,
        )
    };
    if result < 0 || item_id_list.is_null() {
        if !item_id_list.is_null() {
            unsafe { CoTaskMemFree(item_id_list.cast()) };
        }
        return None;
    }

    let mut file_info = unsafe { std::mem::zeroed::<SHFILEINFOW>() };
    let result = unsafe {
        SHGetFileInfoW(
            item_id_list.cast(),
            0,
            &mut file_info,
            std::mem::size_of::<SHFILEINFOW>() as u32,
            SHGFI_PIDL | SHGFI_SYSICONINDEX,
        )
    };
    if result == 0 {
        unsafe { CoTaskMemFree(item_id_list.cast()) };
        return None;
    }

    let jumbo_icon = jumbo_icon_list.and_then(|image_list| unsafe {
        image_list
            .GetIcon(
                file_info.iIcon,
                windows::Win32::UI::Controls::ILD_TRANSPARENT.0,
            )
            .ok()
    });
    let icon = if let Some(icon) = jumbo_icon {
        icon.0
    } else {
        let result = unsafe {
            SHGetFileInfoW(
                item_id_list.cast(),
                0,
                &mut file_info,
                std::mem::size_of::<SHFILEINFOW>() as u32,
                SHGFI_PIDL | SHGFI_ICON | SHGFI_LARGEICON,
            )
        };
        if result == 0 || file_info.hIcon.is_null() {
            unsafe { CoTaskMemFree(item_id_list.cast()) };
            return None;
        }
        file_info.hIcon
    };
    unsafe { CoTaskMemFree(item_id_list.cast()) };
    save_windows_icon(icon, &icon_path)
}

#[cfg(target_os = "windows")]
fn save_windows_icon(
    icon: windows_sys::Win32::UI::WindowsAndMessaging::HICON,
    icon_path: &Path,
) -> Option<PathBuf> {
    use windows_sys::Win32::{
        Graphics::Gdi::{
            BI_RGB, BITMAPINFO, BITMAPINFOHEADER, CreateCompatibleDC, CreateDIBSection,
            DIB_RGB_COLORS, DeleteDC, DeleteObject, HGDIOBJ, SelectObject,
        },
        UI::WindowsAndMessaging::{DI_NORMAL, DestroyIcon, DrawIconEx},
    };

    const ICON_EDGE: i32 = 256;
    let dc = unsafe { CreateCompatibleDC(std::ptr::null_mut()) };
    if dc.is_null() {
        unsafe { DestroyIcon(icon) };
        return None;
    }

    let mut bitmap_info = BITMAPINFO::default();
    bitmap_info.bmiHeader = BITMAPINFOHEADER {
        biSize: std::mem::size_of::<BITMAPINFOHEADER>() as u32,
        biWidth: ICON_EDGE,
        biHeight: -ICON_EDGE,
        biPlanes: 1,
        biBitCount: 32,
        biCompression: BI_RGB,
        biSizeImage: (ICON_EDGE * ICON_EDGE * 4) as u32,
        ..BITMAPINFOHEADER::default()
    };
    let mut bits = std::ptr::null_mut();
    let bitmap = unsafe {
        CreateDIBSection(
            dc,
            &bitmap_info,
            DIB_RGB_COLORS,
            &mut bits,
            std::ptr::null_mut(),
            0,
        )
    };
    if bitmap.is_null() || bits.is_null() {
        if !bitmap.is_null() {
            unsafe { DeleteObject(bitmap as HGDIOBJ) };
        }
        unsafe {
            DeleteDC(dc);
            DestroyIcon(icon);
        }
        return None;
    }

    let previous = unsafe { SelectObject(dc, bitmap as HGDIOBJ) };
    let byte_len = (ICON_EDGE * ICON_EDGE * 4) as usize;
    unsafe { std::ptr::write_bytes(bits.cast::<u8>(), 0, byte_len) };
    let drawn = unsafe {
        DrawIconEx(
            dc,
            0,
            0,
            icon,
            ICON_EDGE,
            ICON_EDGE,
            0,
            std::ptr::null_mut(),
            DI_NORMAL,
        )
    };

    let mut rgba = unsafe { std::slice::from_raw_parts(bits.cast::<u8>(), byte_len) }.to_vec();
    for pixel in rgba.chunks_exact_mut(4) {
        let alpha = u16::from(pixel[3]);
        pixel.swap(0, 2);
        if alpha > 0 && alpha < 255 {
            for channel in &mut pixel[..3] {
                *channel = ((u16::from(*channel) * 255 / alpha).min(255)) as u8;
            }
        }
    }

    if !previous.is_null() && previous as isize != -1 {
        unsafe { SelectObject(dc, previous) };
    }
    unsafe {
        DeleteObject(bitmap as HGDIOBJ);
        DeleteDC(dc);
        DestroyIcon(icon);
    }

    if drawn == 0 {
        return None;
    }
    let image = image::RgbaImage::from_raw(ICON_EDGE as u32, ICON_EDGE as u32, rgba)?;
    image.save(icon_path).ok().map(|()| icon_path.to_path_buf())
}

fn application_entry(
    name: String,
    aliases: Vec<String>,
    path: PathBuf,
    icon_path: Option<PathBuf>,
) -> ApplicationEntry {
    let search_terms = text_search::application_terms(
        std::iter::once(name.as_str()).chain(aliases.iter().map(String::as_str)),
    );
    ApplicationEntry {
        name,
        search_terms,
        path,
        icon_path,
    }
}

#[cfg(target_os = "macos")]
fn macos_app_names(app_path: &Path) -> (String, Vec<String>) {
    let resources = app_path.join("Contents/Resources");
    let mut names = Vec::new();

    for locale in [
        "zh-Hans.lproj",
        "zh_CN.lproj",
        "zh-Hans_CN.lproj",
        "zh.lproj",
        "zh-Hant.lproj",
        "zh_TW.lproj",
        "zh-Hant_TW.lproj",
        "zh-Hant-TW.lproj",
        "zh_HK.lproj",
        "zh-HK.lproj",
        "zh-Hant_HK.lproj",
        "zh-Hant-HK.lproj",
    ] {
        if let Some(name) = plist_display_name(&resources.join(locale).join("InfoPlist.strings")) {
            push_name(&mut names, name);
        }
    }

    let info_plist = app_path.join("Contents/Info.plist");
    append_localized_names_from_loctable(&resources.join("InfoPlist.loctable"), &mut names);
    if let Ok(value) = plist::Value::from_file(info_plist)
        && let Some(dictionary) = value.as_dictionary()
    {
        for key in ["CFBundleDisplayName", "CFBundleName"] {
            if let Some(name) = dictionary.get(key).and_then(plist::Value::as_string)
                && !name.contains("$(")
            {
                push_name(&mut names, name.to_owned());
            }
        }
    }

    push_name(
        &mut names,
        app_path
            .file_stem()
            .unwrap_or_default()
            .to_string_lossy()
            .into_owned(),
    );

    let name = names.first().cloned().unwrap_or_default();
    let aliases = names.into_iter().skip(1).collect();
    (name, aliases)
}

#[cfg(target_os = "macos")]
fn append_localized_names_from_loctable(path: &Path, names: &mut Vec<String>) {
    let Ok(value) = plist::Value::from_file(path) else {
        return;
    };
    let Some(locales) = value.as_dictionary() else {
        return;
    };

    for locale in [
        "zh_CN",
        "zh-Hans-CN",
        "zh-Hans",
        "zh_Hans",
        "zh_TW",
        "zh-Hant-TW",
        "zh-Hant",
        "zh_Hant",
        "zh_HK",
        "zh-Hant-HK",
        "zh",
    ] {
        let Some(dictionary) = locales.get(locale).and_then(plist::Value::as_dictionary) else {
            continue;
        };
        for key in ["CFBundleDisplayName", "CFBundleName"] {
            if let Some(name) = dictionary
                .get(key)
                .and_then(plist::Value::as_string)
                .filter(|name| !name.contains("$("))
            {
                push_name(names, name.to_owned());
            }
        }
    }
}

#[cfg(target_os = "macos")]
fn plist_display_name(path: &Path) -> Option<String> {
    if let Ok(value) = plist::Value::from_file(path)
        && let Some(dictionary) = value.as_dictionary()
        && let Some(name) = ["CFBundleDisplayName", "CFBundleName"]
            .into_iter()
            .find_map(|key| dictionary.get(key).and_then(plist::Value::as_string))
            .filter(|name| !name.contains("$("))
    {
        return Some(name.to_owned());
    }

    let bytes = fs::read(path).ok()?;
    let contents = decode_strings_file(&bytes)?;
    ["CFBundleDisplayName", "CFBundleName"]
        .into_iter()
        .find_map(|key| openstep_string_value(&contents, key))
        .filter(|name| !name.contains("$("))
}

#[cfg(target_os = "macos")]
fn decode_strings_file(bytes: &[u8]) -> Option<String> {
    if bytes.starts_with(&[0xff, 0xfe]) || bytes.starts_with(&[0xfe, 0xff]) {
        let little_endian = bytes.starts_with(&[0xff, 0xfe]);
        let units: Vec<_> = bytes[2..]
            .chunks_exact(2)
            .map(|pair| {
                if little_endian {
                    u16::from_le_bytes([pair[0], pair[1]])
                } else {
                    u16::from_be_bytes([pair[0], pair[1]])
                }
            })
            .collect();
        String::from_utf16(&units).ok()
    } else {
        String::from_utf8(bytes.to_vec()).ok()
    }
}

#[cfg(target_os = "macos")]
fn openstep_string_value(contents: &str, key: &str) -> Option<String> {
    contents.lines().find_map(|line| {
        let line = line.trim();
        let (candidate, value) = line.split_once('=')?;
        if candidate.trim().trim_matches('"') != key {
            return None;
        }
        let value = value
            .trim()
            .trim_end_matches(';')
            .trim()
            .trim_matches('"')
            .replace("\\\"", "\"")
            .replace("\\\\", "\\");
        (!value.is_empty()).then_some(value)
    })
}

#[cfg(target_os = "macos")]
fn push_name(names: &mut Vec<String>, name: String) {
    if !name.trim().is_empty() && !names.iter().any(|existing| existing == &name) {
        names.push(name);
    }
}

#[cfg(target_os = "macos")]
fn macos_app_icon(app_path: &Path) -> Option<PathBuf> {
    let resources = app_path.join("Contents/Resources");
    let plist = plist::Value::from_file(app_path.join("Contents/Info.plist")).ok();
    let declared_name = plist
        .as_ref()
        .and_then(plist::Value::as_dictionary)
        .and_then(|dictionary| dictionary.get("CFBundleIconFile"))
        .and_then(plist::Value::as_string);

    let source = declared_name
        .map(PathBuf::from)
        .map(|name| {
            if name.extension().is_some() {
                resources.join(name)
            } else {
                resources.join(name).with_extension("icns")
            }
        })
        .filter(|path| path.exists())
        .or_else(|| {
            let conventional = resources.join("AppIcon.icns");
            conventional.exists().then_some(conventional)
        })
        .or_else(|| {
            fs::read_dir(&resources).ok()?.flatten().find_map(|entry| {
                let path = entry.path();
                path.extension()
                    .is_some_and(|extension| extension.eq_ignore_ascii_case("icns"))
                    .then_some(path)
            })
        });

    source
        .as_deref()
        .and_then(cache_icns_as_png)
        .or_else(|| cache_nsworkspace_icon_as_png(app_path))
}

#[cfg(target_os = "macos")]
fn is_icns_image_visible(image: &icns::Image) -> bool {
    match image.pixel_format() {
        icns::PixelFormat::RGBA => image.data().chunks_exact(4).any(|pixel| pixel[3] > 8),
        icns::PixelFormat::GrayAlpha => image.data().chunks_exact(2).any(|pixel| pixel[1] > 8),
        _ => !image.data().is_empty(),
    }
}

#[cfg(target_os = "macos")]
fn cache_icns_as_png(source: &Path) -> Option<PathBuf> {
    let modified = source
        .metadata()
        .ok()?
        .modified()
        .ok()?
        .duration_since(UNIX_EPOCH)
        .ok()?
        .as_secs();
    let mut hasher = DefaultHasher::new();
    "icns-v2".hash(&mut hasher);
    source.hash(&mut hasher);
    modified.hash(&mut hasher);

    let cache_dir = home_dir()?.join("Library/Caches/io.github.jclee777.jump1/icons");
    fs::create_dir_all(&cache_dir).ok()?;
    let target = cache_dir.join(format!("{:016x}.png", hasher.finish()));
    if target.exists() {
        return Some(target);
    }

    let family = icns::IconFamily::read(BufReader::new(File::open(source).ok()?)).ok()?;
    let icon_type = family
        .available_icons()
        .into_iter()
        .min_by_key(|icon_type| {
            let width = icon_type.pixel_width();
            if width >= 64 {
                width - 64
            } else {
                10_000 + 64 - width
            }
        })?;
    let image = family.get_icon_with_type(icon_type).ok()?;
    if !is_icns_image_visible(&image) {
        return None;
    }
    let temporary = target.with_extension("png.tmp");
    image
        .write_png(BufWriter::new(File::create(&temporary).ok()?))
        .ok()?;
    fs::rename(&temporary, &target).ok()?;
    Some(target)
}

#[cfg(target_os = "macos")]
fn cache_nsworkspace_icon_as_png(app_path: &Path) -> Option<PathBuf> {
    use objc2::{msg_send, rc::Retained, runtime::AnyObject};
    use objc2_app_kit::NSWorkspace;
    use objc2_foundation::{NSData, NSString};

    let modified = app_path
        .metadata()
        .ok()?
        .modified()
        .ok()?
        .duration_since(UNIX_EPOCH)
        .ok()?
        .as_secs();
    let mut hasher = DefaultHasher::new();
    "nsworkspace-v1".hash(&mut hasher);
    app_path.hash(&mut hasher);
    modified.hash(&mut hasher);

    let cache_dir = home_dir()?.join("Library/Caches/io.github.jclee777.jump1/icons");
    fs::create_dir_all(&cache_dir).ok()?;
    let target = cache_dir.join(format!("{:016x}.png", hasher.finish()));
    if target.exists() {
        return Some(target);
    }

    let (width, height, mut pixels) = objc2::rc::autoreleasepool(|_| {
        let path_str = app_path.to_str()?;
        let ns_path = NSString::from_str(path_str);
        let workspace = NSWorkspace::sharedWorkspace();
        let ns_image: Option<Retained<AnyObject>> =
            unsafe { msg_send![&workspace, iconForFile: &*ns_path] };
        let ns_image = ns_image?;
        let tiff_data: Option<Retained<NSData>> =
            unsafe { msg_send![&ns_image, TIFFRepresentation] };
        let tiff_data = tiff_data?;
        let bytes = unsafe { tiff_data.as_bytes_unchecked() };
        decode_image_data_thumbnail(bytes, 128)
    })?;
    if !pixels.chunks_exact(4).any(|pixel| pixel[3] > 8) {
        return None;
    }
    for pixel in pixels.chunks_exact_mut(4) {
        let alpha = pixel[3] as u16;
        if alpha > 0 && alpha < 255 {
            pixel[0] = ((pixel[0] as u16 * 255 + alpha / 2) / alpha).min(255) as u8;
            pixel[1] = ((pixel[1] as u16 * 255 + alpha / 2) / alpha).min(255) as u8;
            pixel[2] = ((pixel[2] as u16 * 255 + alpha / 2) / alpha).min(255) as u8;
        }
    }

    let rgba = image::RgbaImage::from_raw(width, height, pixels)?;
    let temporary = target.with_extension("png.tmp");
    rgba.save_with_format(&temporary, image::ImageFormat::Png)
        .ok()?;
    fs::rename(&temporary, &target).ok()?;
    Some(target)
}

#[cfg(target_os = "linux")]
fn resolve_linux_icon(value: &str) -> Option<PathBuf> {
    let requested = PathBuf::from(value);
    if requested.is_absolute() {
        return requested.exists().then_some(requested);
    }

    let mut roots = Vec::new();
    if let Some(home) = home_dir() {
        roots.push(home.join(".local/share/icons"));
        roots.push(home.join(".icons"));
    }
    roots.push(PathBuf::from("/usr/share/icons"));
    roots.push(PathBuf::from("/usr/share/pixmaps"));

    let file_names: Vec<_> = if requested.extension().is_some() {
        vec![requested]
    } else {
        ["png", "svg", "ico"]
            .into_iter()
            .map(|extension| requested.with_extension(extension))
            .collect()
    };
    let locations = [
        "",
        "hicolor/64x64/apps",
        "hicolor/48x48/apps",
        "hicolor/32x32/apps",
        "hicolor/scalable/apps",
        "Adwaita/64x64/apps",
        "Adwaita/48x48/apps",
        "Adwaita/scalable/apps",
    ];

    roots.into_iter().find_map(|root| {
        locations.iter().find_map(|location| {
            file_names.iter().find_map(|file_name| {
                let candidate = root.join(location).join(file_name);
                candidate.exists().then_some(candidate)
            })
        })
    })
}
