//! What's different on a phone or tablet: the touch layout and wording, and talking to
//! Android (pausing in the background, the Back button).
//!
//! To try the phone layout on a computer, set the SOLITAIRE_PHONE environment variable
//! to 1 and make the window tall and narrow (or short and wide).

use std::sync::OnceLock;

/// Whether to use the touch layout: always on Android, never on a computer unless asked.
pub fn is_phone() -> bool {
    static PHONE: OnceLock<bool> = OnceLock::new();
    *PHONE.get_or_init(|| cfg!(target_os = "android") || std::env::var_os("SOLITAIRE_PHONE").is_some())
}

/// The wording for a computer, or the one for a touch screen.
pub fn wording<'a>(computer: &'a str, phone: &'a str) -> &'a str {
    if is_phone() {
        phone
    } else {
        computer
    }
}

/// Whether the app is on screen. When it isn't, the game stops drawing, so it uses no
/// battery in the background.
pub fn on_screen() -> bool {
    #[cfg(target_os = "android")]
    return android::ON_SCREEN.load(std::sync::atomic::Ordering::SeqCst);
    #[cfg(not(target_os = "android"))]
    true
}

/// Ask for another frame. Android only draws when asked (see `window_conf`); everywhere
/// else, frames keep coming by themselves.
pub fn ask_for_next_frame() {
    #[cfg(target_os = "android")]
    macroquad::miniquad::window::schedule_update();
}

/// If the game ever crashes on a phone, write down why: nobody sees a terminal there.
/// MainActivity shows the note the next time the app opens.
pub fn record_crashes() {
    #[cfg(target_os = "android")]
    {
        let log = std::panic::take_hook(); // miniquad's, which writes to Android's log
        std::panic::set_hook(Box::new(move |info| {
            if let Some(dir) = std::env::var_os("SOLITAIRE_DIR") {
                let note = format!("Version {}\n{}", env!("CARGO_PKG_VERSION"), info);
                let _ = std::fs::write(std::path::Path::new(&dir).join("crash.txt"), note);
            }
            log(info);
        }));
    }
}

/// Go back to the home screen, as the Back button does when there's nothing to close.
pub fn leave() {
    #[cfg(target_os = "android")]
    android::leave();
}

/// Fetch a file into the game's folder, in the background. `done` hears whether it worked.
#[cfg(target_os = "android")]
pub fn fetch(url: &str, to: &str, done: std::sync::mpsc::Sender<bool>) {
    *android::FETCHING.lock().unwrap() = Some(done);
    android::call_with_text("fetch", &[url, to]);
}

/// Hand the downloaded update to Android's installer, which asks the player.
#[cfg(target_os = "android")]
pub fn install_update() {
    android::call_with_text("installUpdate", &[]);
}

/// Open a page in the browser.
#[cfg(target_os = "android")]
pub fn open_page(url: &str) {
    android::call_with_text("openPage", &[url]);
}

#[cfg(target_os = "android")]
mod android {
    use macroquad::miniquad::native::android::{attach_jni_env, ndk_sys, ndk_utils, ACTIVITY};
    use std::ffi::CString;
    use std::sync::atomic::{AtomicBool, Ordering};
    use std::sync::mpsc::Sender;
    use std::sync::Mutex;

    // Android's own libraries that miniquad (windows) and macroquad's sound use.
    #[link(name = "android")]
    #[link(name = "log")]
    #[link(name = "OpenSLES")]
    extern "C" {}

    pub static ON_SCREEN: AtomicBool = AtomicBool::new(true);

    /// Who to tell when the file being fetched is here. There's one at a time.
    pub static FETCHING: Mutex<Option<Sender<bool>>> = Mutex::new(None);

    /// Where the app starts (called by miniquad when the activity is created).
    #[no_mangle]
    pub extern "C" fn quad_main() {
        crate::main();
    }

    /// `MainActivity.setOnScreen`: the app came to the front or left it.
    #[no_mangle]
    pub extern "C" fn Java_com_mobereal_solitaire_MainActivity_setOnScreen(_env: *mut ndk_sys::JNIEnv, _class: ndk_sys::jobject, on: ndk_sys::jboolean) {
        ON_SCREEN.store(on != 0, Ordering::SeqCst);
    }

    /// `MainActivity.fetched`: the file is here, or couldn't be fetched.
    #[no_mangle]
    pub extern "C" fn Java_com_mobereal_solitaire_MainActivity_fetched(_env: *mut ndk_sys::JNIEnv, _class: ndk_sys::jobject, ok: ndk_sys::jboolean) {
        if let Some(done) = FETCHING.lock().ok().and_then(|mut f| f.take()) {
            let _ = done.send(ok != 0);
        }
    }

    /// Call a method of MainActivity that takes up to two texts and returns nothing.
    pub fn call_with_text(method: &str, texts: &[&str]) {
        // SAFETY: called from the game's own thread, which is already attached to Java, for
        // methods of MainActivity that catch their own exceptions.
        unsafe {
            let env = attach_jni_env();
            let java: Vec<ndk_sys::jobject> = texts
                .iter()
                .map(|t| {
                    let text = CString::new(*t).unwrap_or_default();
                    (**env).NewStringUTF.unwrap()(env, text.as_ptr())
                })
                .collect();
            match java[..] {
                [] => ndk_utils::call_void_method!(env, ACTIVITY, method, "()V"),
                [a] => ndk_utils::call_void_method!(env, ACTIVITY, method, "(Ljava/lang/String;)V", a),
                [a, b, ..] => ndk_utils::call_void_method!(env, ACTIVITY, method, "(Ljava/lang/String;Ljava/lang/String;)V", a, b),
            }
            for text in java {
                (**env).DeleteLocalRef.unwrap()(env, text);
            }
        }
    }

    pub fn leave() {
        // SAFETY: called from the game's own thread, which is already attached to Java;
        // `leave` is a method of MainActivity with no arguments.
        unsafe {
            let env = attach_jni_env();
            ndk_utils::call_void_method!(env, ACTIVITY, "leave", "()V");
        }
    }
}
