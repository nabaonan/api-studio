//! Opens the RustAPI Studio window, or, with `--screenshot <file.png>`,
//! opens it without taking focus, draws for a moment, writes the window's
//! picture and exits.

#![cfg_attr(target_os = "windows", windows_subsystem = "windows")]

#[cfg(target_os = "linux")]
use nsh_platform_linux as platform;
#[cfg(target_os = "macos")]
use nsh_platform_macos as platform;
#[cfg(target_os = "windows")]
use nsh_platform_windows as platform;

/// The `FILE *` and mode the original launcher hands to `freopen` for one
/// descriptor, decompiled from `sub_100000608` @ `0x100000608`:
///
/// | fd | stream | GOT | mode | mode byte |
/// | --- | --- | --- | --- | --- |
/// | 0 | `__stdinp` | `0x100004000` | `"r"` | `0x1000007E3` |
/// | 1 | `__stdoutp` | `0x100004010` | `"w"` | `0x1000007E5` |
/// | 2 | `__stderrp` | `0x100004008` | `"w"` | `0x1000007E5` |
///
/// The bytes at `0x1000007D9` are `/dev/null\0r\0w\0`, so there is no fourth
/// mode. Kept separate from the probing loop so the mapping is pinned by a test
/// to the original's three `freopen` call sites (`0x100000694`, `0x1000006C8`,
/// `0x1000006FC`).
#[cfg(target_os = "macos")]
fn stdio_repair_for(fd: i32) -> Option<(*mut libc::FILE, &'static std::ffi::CStr)> {
    // The streams the original passes as `freopen`'s third argument, loaded
    // from the GOT before each call: `__stdinp` @ 0x100004000, `__stdoutp` @
    // 0x100004010, `__stderrp` @ 0x100004008.
    extern "C" {
        static mut __stdinp: *mut libc::FILE;
        static mut __stdoutp: *mut libc::FILE;
        static mut __stderrp: *mut libc::FILE;
    }

    // SAFETY: these are the C runtime's own `FILE *` globals; reading the
    // pointer value does not dereference it.
    let streams = unsafe { [__stdinp, __stdoutp, __stderrp] };
    match fd {
        // "r" is the byte at 0x1000007E3, "w" the byte at 0x1000007E5.
        0 => Some((streams[0], c"r")),
        1 => Some((streams[1], c"w")),
        2 => Some((streams[2], c"w")),
        _ => None,
    }
}

/// The original launcher's closed-stdio guard, decompiled from
/// `sub_100000608` @ `0x100000608`: `fstat(0)`, `fstat(1)`, `fstat(2)`; when a
/// call returns a negative value and `errno` is `EBADF` (9) the stream is
/// reopened with `freopen("/dev/null", mode, stream)`. macOS starts a
/// Finder-launched app without a terminal, so those descriptors can be closed;
/// the guard keeps the first log write from failing.
///
/// `entry` @ `0x1000005A8` calls this guard before anything else (call site
/// `0x1000005BC`). Using `freopen` also repairs the `FILE` object, which is what
/// the original's `__stdinp/__stdoutp/__stderrp` slots point at; `open` +
/// `dup2` only repaired the descriptor.
#[cfg(target_os = "macos")]
fn guard_closed_stdio() {
    use std::mem::MaybeUninit;

    unsafe {
        for fd in 0..=2 {
            let mut stat = MaybeUninit::<libc::stat>::uninit();
            // fstat(0) @ 0x100000634, fstat(1) @ 0x100000644,
            // fstat(2) @ 0x100000654. The original tests the sign bit with
            // `tbnz w0,#0x1f` (@ 0x100000638/648/658), not equality with 0,
            // so a non-negative return skips the repair.
            if libc::fstat(fd, stat.as_mut_ptr()) >= 0 {
                continue;
            }
            // The original compares errno with 9 (EBADF) at 0x100000670,
            // 0x1000006A4 and 0x1000006D8; every other error is ignored.
            if *libc::__error() != libc::EBADF {
                continue;
            }
            let Some((stream, mode)) = stdio_repair_for(fd) else {
                continue;
            };
            // "/dev/null" @ 0x1000007D9 is shared by all three calls.
            libc::freopen(c"/dev/null".as_ptr(), mode.as_ptr(), stream);
        }
    }
}

#[cfg(any(target_os = "linux", target_os = "macos", target_os = "windows"))]
fn main() -> impl std::process::Termination {
    // Before anything can write to stdout or stderr (entry @ 0x1000005A8 calls
    // the guard first as well).
    #[cfg(target_os = "macos")]
    guard_closed_stdio();

    let shot = screenshot_arg();
    #[cfg(any(target_os = "linux", target_os = "macos", target_os = "windows"))]
    if let Some(path) = shot.as_deref() {
        ensure_screenshot_dir(path);
    }
    #[cfg(target_os = "macos")]
    if let Some(path) = shot.clone() {
        schedule_shot(path);
    }
    // AppKit's own `center()` chooses the display the pointer is on, and a
    // saved placement can keep opening on a secondary display the person is
    // not looking at. Put the workspace on the primary display, in front.
    #[cfg(target_os = "macos")]
    if shot.is_none() {
        place_on_main_screen();
    }
    // Read the saved appearance before the first frame: the tokens, the
    // corner style and the text size are all in place before anything draws.
    let prefs = apifox_studio::theme::ThemePrefs::startup();
    apifox_studio::theme::publish(&prefs);
    let tokens = apifox_studio::theme::tokens_for(&prefs);
    let root = platform::Root::of::<apifox_studio::App>()
        .app_id("com.example.rustapi-studio")
        .tokens(tokens);
    platform::run_app(
        platform::AppSource::Rust(root),
        platform::AppOptions {
            title: "RustAPI Studio".to_owned(),
            #[cfg(any(target_os = "linux", target_os = "windows"))]
            app_id: "com.example.rustapi-studio".to_owned(),
            size: window_size(),
            background: shot.is_some(),
            // The saved appearance (light, dark or the system's).
            appearance: prefs.appearance(),
            ..Default::default()
        },
    )
}

#[cfg(any(target_os = "linux", target_os = "macos", target_os = "windows"))]
fn window_size() -> (i32, i32) {
    let Ok(value) = std::env::var("RUSTAPI_SIZE") else {
        return (1507, 987);
    };
    let Some((w, h)) = value.split_once('x') else {
        return (1507, 987);
    };
    match (w.trim().parse::<i32>(), h.trim().parse::<i32>()) {
        (Ok(w), Ok(h)) if w >= 320 && h >= 480 => (w, h),
        _ => (1507, 987),
    }
}

#[cfg(any(target_os = "linux", target_os = "macos", target_os = "windows"))]
fn screenshot_arg() -> Option<std::path::PathBuf> {
    let mut args = std::env::args_os().skip(1);
    while let Some(arg) = args.next() {
        let arg = arg.to_string_lossy();
        if arg == "--screenshot" {
            return args.next().map(std::path::PathBuf::from);
        }
        if let Some(path) = arg.strip_prefix("--screenshot=") {
            return Some(std::path::PathBuf::from(path));
        }
    }
    None
}

/// Make the folder the picture will be written into. `writeToFile` (and the
/// equivalents on the other platforms) does not create missing parents, so a
/// path such as `shots/today/now.png` used to fail after the window had
/// already drawn — the app said it saved, and no file existed.
#[cfg(any(target_os = "linux", target_os = "macos", target_os = "windows"))]
fn ensure_screenshot_dir(path: &std::path::Path) {
    if let Some(parent) = path.parent() {
        if !parent.as_os_str().is_empty() {
            if let Err(error) = std::fs::create_dir_all(parent) {
                eprintln!("screenshot folder {}: {error}", parent.display());
            }
        }
    }
}

#[cfg(target_os = "macos")]
fn place_on_main_screen() {
    use std::sync::atomic::{AtomicBool, Ordering};
    use std::sync::Arc;

    let done = Arc::new(AtomicBool::new(false));
    let worker = done.clone();
    std::thread::spawn(move || {
        // The window appears a little after the run loop starts, and Native
        // Shell may reapply a saved placement once it shows. Keep checking
        // for a few seconds, and put it back on the primary display
        // whenever it is not there.
        for _ in 0..24 {
            std::thread::sleep(std::time::Duration::from_millis(500));
            let done = worker.clone();
            if done.load(Ordering::Relaxed) {
                break;
            }
            dispatch2::DispatchQueue::main().exec_async(move || {
                if place_workspace_on_primary() {
                    done.store(true, Ordering::Relaxed);
                }
            });
        }
    });
}

/// Centers the largest visible window on the primary display and brings the
/// app forward. Returns false while there is no window yet, so the caller
/// can keep trying.
#[cfg(target_os = "macos")]
fn place_workspace_on_primary() -> bool {
    use platform::objc2::MainThreadMarker;
    use platform::objc2_app_kit::{NSApplication, NSScreen};

    let Some(mtm) = MainThreadMarker::new() else {
        return false;
    };
    let app = NSApplication::sharedApplication(mtm);
    let windows = app.windows();
    let Some(window) = windows
        .iter()
        .filter(|w| w.isVisible() && w.contentView().is_some())
        .max_by(|a, b| {
            let area = |w: &platform::objc2_app_kit::NSWindow| {
                let f = w.frame();
                f.size.width * f.size.height
            };
            area(a).total_cmp(&area(b))
        })
    else {
        return false;
    };
    let Some(screen) = NSScreen::screens(mtm).firstObject() else {
        return false;
    };
    let area = screen.visibleFrame();
    let frame = window.frame();
    let mid_x = frame.origin.x + frame.size.width / 2.0;
    let mid_y = frame.origin.y + frame.size.height / 2.0;
    let on_primary = mid_x >= area.origin.x
        && mid_x <= area.origin.x + area.size.width
        && mid_y >= area.origin.y
        && mid_y <= area.origin.y + area.size.height;
    if on_primary {
        window.makeKeyAndOrderFront(None);
        app.activate();
        return true;
    }
    let size = frame.size;
    let x = area.origin.x + ((area.size.width - size.width) / 2.0).max(0.0);
    let y = area.origin.y + area.size.height
        - size.height
        - ((area.size.height - size.height) / 2.0).max(0.0);
    window.setFrameOrigin(objc2_core_foundation::CGPoint::new(x, y));
    window.makeKeyAndOrderFront(None);
    #[allow(deprecated)]
    app.activateIgnoringOtherApps(true);
    true
}

#[cfg(target_os = "macos")]
fn schedule_shot(path: std::path::PathBuf) {
    std::thread::spawn(move || {
        let delay = std::env::var("RUSTAPI_SHOT_DELAY_MS")
            .ok()
            .and_then(|value| value.parse::<u64>().ok())
            .unwrap_or(4000);
        // A cold start (or a window server without a fresh surface) can hand
        // back an empty frame on the first try. Take the picture, retry when
        // it has no detail, and quit only after the last attempt.
        std::thread::sleep(std::time::Duration::from_millis(delay));
        for attempt in 0..4 {
            if attempt > 0 {
                std::thread::sleep(std::time::Duration::from_millis(1500));
            }
            let (sender, receiver) = std::sync::mpsc::channel();
            let target = path.clone();
            dispatch2::DispatchQueue::main().exec_async(move || {
                let _ = sender.send(capture(&target));
            });
            match receiver.recv_timeout(std::time::Duration::from_secs(30)) {
                Ok(Ok(true)) => break,
                Ok(Ok(false)) => eprintln!("screenshot: no detail yet (attempt {})", attempt + 1),
                Ok(Err(error)) => eprintln!("screenshot: {error}"),
                Err(_) => eprintln!("screenshot: the main thread did not answer"),
            }
        }
        dispatch2::DispatchQueue::main().exec_async(platform::quit_app);
    });
}

#[cfg(target_os = "macos")]
fn capture(path: &std::path::Path) -> Result<bool, String> {
    use platform::objc2::MainThreadMarker;
    use platform::objc2_app_kit::{
        NSApplication, NSBitmapImageFileType, NSBitmapImageRep, NSScreen,
    };
    use platform::objc2_foundation::{NSArray, NSDictionary, NSString};

    let mtm = MainThreadMarker::new().ok_or("not on the main thread")?;
    let app = NSApplication::sharedApplication(mtm);
    let windows = app.windows();
    let window = windows
        .iter()
        .find(|w| w.isVisible())
        .or_else(|| windows.iter().next())
        .ok_or("no window")?;
    let view = window.contentView().ok_or("no content view")?;

    // The window as the window server composites it: Core Animation's own
    // rendering, not just what AppKit draws in process.
    use objc2_core_foundation::{CFArray, CFRetained, CGPoint, CGRect, CGSize};
    use objc2_core_graphics::CGImage;

    type CreateImageFromArray = unsafe extern "C" fn(CGRect, *const CFArray, u32) -> *mut CGImage;
    let symbol = unsafe {
        libc::dlsym(
            libc::RTLD_DEFAULT,
            c"CGWindowListCreateImageFromArray".as_ptr(),
        )
    };
    if symbol.is_null() {
        return Err("CGWindowListCreateImageFromArray is missing".into());
    }
    let create: CreateImageFromArray = unsafe { std::mem::transmute(symbol) };

    let bounds = view.bounds();
    let frame = window.convertRectToScreen(view.convertRect_toView(bounds, None));
    let primary = NSScreen::screens(mtm)
        .firstObject()
        .ok_or("there is no screen")?
        .frame();
    let rect = CGRect::new(
        CGPoint::new(
            frame.origin.x,
            primary.size.height - frame.origin.y - frame.size.height,
        ),
        CGSize::new(frame.size.width, frame.size.height),
    );
    let mut values: Vec<*const std::ffi::c_void> =
        vec![window.windowNumber() as usize as *const std::ffi::c_void];
    let array = unsafe {
        CFArray::new(
            None,
            values.as_mut_ptr(),
            values.len() as isize,
            std::ptr::null(),
        )
    }
    .ok_or("cannot make the window list")?;
    let image = unsafe { create(rect, &*array, 1 << 3) };
    let image = std::ptr::NonNull::new(image).ok_or("the window server gave no picture")?;
    let image = unsafe { CFRetained::from_raw(image) };
    let mut rep = NSBitmapImageRep::initWithCGImage(
        <NSBitmapImageRep as platform::objc2::AnyThread>::alloc(),
        &image,
    );
    // A locked or fully covered screen, or a window that has not drawn its
    // first frame, makes the window server hand back a blank picture. The
    // view's own layer tree can still be drawn in process, so fall back to it
    // and keep screenshot mode useful.
    let mut detailed = !bitmap_has_no_detail(&rep);
    if !detailed {
        match render_view_layer(&view, &window) {
            Ok(fallback) => {
                detailed = !bitmap_has_no_detail(&fallback);
                rep = fallback;
            }
            Err(error) => eprintln!("screenshot fallback: {error}"),
        }
    }
    let props = NSDictionary::<NSString, platform::objc2::runtime::AnyObject>::new();
    let data =
        unsafe { rep.representationUsingType_properties(NSBitmapImageFileType::PNG, &props) }
            .ok_or("cannot encode PNG")?;
    let path = NSString::from_str(&path.to_string_lossy());
    data.writeToFile_atomically(&path, true);
    let _ = NSArray::<platform::objc2::runtime::AnyObject>::new();
    eprintln!("screenshot written: {path}");
    Ok(detailed)
}

/// True when the picture carries no readable detail: a blank or nearly blank
/// surface. A drawn workspace spreads over hundreds of colours even at this
/// coarse sampling, while an empty frame stays within a handful.
#[cfg(target_os = "macos")]
fn bitmap_has_no_detail(rep: &platform::objc2_app_kit::NSBitmapImageRep) -> bool {
    use platform::objc2_app_kit::NSImageRep;
    const SAMPLES_X: isize = 32;
    const SAMPLES_Y: isize = 24;
    const ENOUGH_DETAIL: usize = 8;
    let data = rep.bitmapData();
    if data.is_null() {
        return true;
    }
    let width = NSImageRep::pixelsWide(rep);
    let height = NSImageRep::pixelsHigh(rep);
    let row = rep.bytesPerRow();
    let bpp = (rep.bitsPerSample() / 8) * rep.samplesPerPixel();
    if width < 2 || height < 2 || row <= 0 || bpp < 3 {
        return false;
    }
    let mut colours: Vec<(u8, u8, u8)> = Vec::new();
    for gy in 0..SAMPLES_Y {
        for gx in 0..SAMPLES_X {
            let x = (width - 1) * gx / (SAMPLES_X - 1);
            let y = (height - 1) * gy / (SAMPLES_Y - 1);
            let offset = y * row + x * bpp;
            // SAFETY: offsets stay inside the bitmap that AppKit allocated.
            let pixel = unsafe {
                (
                    *data.offset(offset),
                    *data.offset(offset + 1),
                    *data.offset(offset + 2),
                )
            };
            if !colours.contains(&pixel) {
                colours.push(pixel);
                if colours.len() > ENOUGH_DETAIL {
                    return false;
                }
            }
        }
    }
    true
}

/// Draw the window's view hierarchy into a bitmap in process. Unlike a
/// window-server capture this works while the screen is locked or the window
/// is covered.
#[cfg(target_os = "macos")]
fn render_view_layer(
    view: &platform::objc2_app_kit::NSView,
    window: &platform::objc2_app_kit::NSWindow,
) -> Result<platform::objc2::rc::Retained<platform::objc2_app_kit::NSBitmapImageRep>, String> {
    use platform::objc2::msg_send;
    use platform::objc2::rc::Retained;
    use platform::objc2::runtime::AnyObject;
    use platform::objc2::AnyThread;
    use platform::objc2_app_kit::{
        NSBitmapImageRep, NSCalibratedRGBColorSpace, NSColorSpaceName, NSGraphicsContext,
    };

    let bounds = view.bounds();
    let scale = window.backingScaleFactor();
    if bounds.size.width < 1.0 || bounds.size.height < 1.0 {
        return Err("the window has no area".into());
    }
    let width = (bounds.size.width * scale).round() as isize;
    let height = (bounds.size.height * scale).round() as isize;
    let color_space: &NSColorSpaceName = unsafe { NSCalibratedRGBColorSpace };
    let rep = unsafe {
        NSBitmapImageRep::initWithBitmapDataPlanes_pixelsWide_pixelsHigh_bitsPerSample_samplesPerPixel_hasAlpha_isPlanar_colorSpaceName_bytesPerRow_bitsPerPixel(
            NSBitmapImageRep::alloc(),
            std::ptr::null_mut(),
            width,
            height,
            8,
            4,
            true,
            false,
            color_space,
            0,
            0,
        )
    }
    .ok_or("cannot make a bitmap")?;
    let context = NSGraphicsContext::graphicsContextWithBitmapImageRep(&rep)
        .ok_or("cannot make a drawing context")?;
    let cg = context.CGContext();
    objc2_core_graphics::CGContext::scale_ctm(Some(&cg), scale, scale);
    let layer: Option<Retained<AnyObject>> = unsafe { msg_send![view, layer] };
    let layer = layer.ok_or("the window view has no layer")?;
    let _: () = unsafe { msg_send![&layer, renderInContext: &*cg] };
    Ok(rep)
}

#[cfg(not(any(target_os = "linux", target_os = "macos", target_os = "windows")))]
compile_error!(
    "Run this binary on macOS, Windows or Linux; package the crate with nsh for iOS, Android and the web."
);

#[cfg(all(test, target_os = "macos"))]
mod launcher_tests {
    use super::*;

    /// `sub_100000608` @ 0x100000608 uses `"r"` for fd 0 and `"w"` for fd 1
    /// and fd 2, and has no fourth branch.
    #[test]
    fn closed_stdio_modes_follow_the_original() {
        assert_eq!(stdio_repair_for(0).expect("stdin").1, c"r");
        assert_eq!(stdio_repair_for(1).expect("stdout").1, c"w");
        assert_eq!(stdio_repair_for(2).expect("stderr").1, c"w");
        assert!(stdio_repair_for(3).is_none());
        assert!(stdio_repair_for(-1).is_none());
    }
}
