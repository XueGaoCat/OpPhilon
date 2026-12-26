//! Small platform bridge for mobile text input prompts.
//!
//! Macroquad renders into a `SurfaceView`/`CAMetalLayer`, so the in-game
//! character queue is not a reliable replacement for a real soft keyboard.
//! Mobile builds ask the platform for a native prompt instead. The game keeps
//! polling the result and stays fully in charge of saving the profile.

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum TextResult {
    Text(String),
    Cancelled,
}

/// True when the platform bridge should be used instead of in-game typing.
pub fn available() -> bool {
    cfg!(any(target_os = "android", target_os = "ios"))
}

#[cfg(not(any(target_os = "android", target_os = "ios")))]
mod imp {
    use super::TextResult;

    pub fn begin_text_input(
        _title: &str,
        _initial: &str,
        _max_chars: usize,
        _multiline: bool,
    ) -> bool {
        false
    }
    pub fn poll_text_input() -> Option<TextResult> {
        None
    }
    pub fn is_text_input_open() -> bool {
        false
    }
    pub fn cancel_text_input() {}
}

#[cfg(target_os = "android")]
mod imp {
    use super::TextResult;
    use jni::{
        jni_sig, jni_str,
        objects::{JObject, JString, JValue},
        JavaVM,
    };
    use macroquad::miniquad::native::android::ACTIVITY;

    fn with_env<T>(
        f: impl FnOnce(&mut jni::Env<'_>) -> jni::errors::Result<T>,
    ) -> Option<T> {
        let context = ndk_context::android_context();
        // SAFETY: the Activity loader initialised the VM before startup and
        // keeps it alive for the lifetime of the process.
        let vm = unsafe { JavaVM::from_raw(context.vm().cast::<jni::sys::JavaVM>()) };
        vm.attach_current_thread(|env| f(env)).ok()
    }

    /// FindClass on a Rust-owned thread uses the bootstrap class loader, which
    /// cannot see application classes. Call instance methods on Miniquad's
    /// Activity global reference instead; MainActivity forwards them to
    /// MobileUi in Java.
    fn activity<'local>(env: &mut jni::Env<'local>) -> jni::errors::Result<JObject<'local>> {
        let raw = unsafe { ACTIVITY };
        if raw.is_null() {
            return Err(jni::errors::Error::NullPtr("android activity"));
        }
        // SAFETY: Miniquad stores a global reference in ACTIVITY during
        // Activity.onCreate and keeps it until the Activity is destroyed.
        Ok(unsafe { JObject::from_raw(env, raw as jni::sys::jobject) })
    }

    pub fn begin_text_input(
        title: &str,
        initial: &str,
        max_chars: usize,
        multiline: bool,
    ) -> bool {
        let max = max_chars.min(i32::MAX as usize) as jni::sys::jint;
        with_env(|env| {
            let activity = activity(env)?;
            let title = env.new_string(title)?;
            let initial = env.new_string(initial)?;
            env.call_method(
                &activity,
                jni_str!("mobileOpenInput"),
                jni_sig!("(Ljava/lang/String;Ljava/lang/String;IZ)V"),
                &[
                    JValue::Object(&title),
                    JValue::Object(&initial),
                    JValue::Int(max),
                    JValue::Bool(multiline),
                ],
            )?;
            Ok(())
        })
        .is_some()
    }

    pub fn poll_text_input() -> Option<TextResult> {
        with_env(|env| {
            let activity = activity(env)?;
            let state = env
                .call_method(
                    &activity,
                    jni_str!("mobileTakeInputState"),
                    jni_sig!("()I"),
                    &[],
                )?
                .i()?;
            if state == 1 {
                let text = env
                    .call_method(
                        &activity,
                        jni_str!("mobileTakeInputText"),
                        jni_sig!("()Ljava/lang/String;"),
                        &[],
                    )?
                    .l()?;
                let text = unsafe { JString::from_raw(env, text.as_raw()) };
                Ok(Some(TextResult::Text(text.to_string())))
            } else if state == 2 {
                Ok(Some(TextResult::Cancelled))
            } else {
                Ok(None)
            }
        })
        .flatten()
    }

    pub fn is_text_input_open() -> bool {
        with_env(|env| {
            let activity = activity(env)?;
            Ok(env
                .call_method(
                    &activity,
                    jni_str!("mobileInputOpen"),
                    jni_sig!("()Z"),
                    &[],
                )?
                .z()?)
        })
        .unwrap_or(false)
    }

    pub fn cancel_text_input() {
        let _ = with_env(|env| {
            let activity = activity(env)?;
            env.call_method(
                &activity,
                jni_str!("mobileCloseInput"),
                jni_sig!("()V"),
                &[],
            )?;
            Ok(())
        });
    }
}

#[cfg(target_os = "ios")]
mod imp {
    use super::TextResult;
    use block2::RcBlock;
    use objc2::MainThreadMarker;
    use objc2_foundation::NSString;
    use objc2_ui_kit::{
        UIAlertAction, UIAlertActionStyle, UIAlertController, UIAlertControllerStyle,
        UIApplication,
    };
    use std::ffi::c_void;
    use std::ptr::NonNull;
    use std::sync::Mutex;

    struct State {
        open: bool,
        result: Option<Result<String, ()>>,
    }
    static STATE: Mutex<State> = Mutex::new(State { open: false, result: None });

    struct Request {
        title: String,
        initial: String,
    }

    #[link(name = "System")]
    unsafe extern "C" {
        fn dispatch_get_main_queue() -> *mut c_void;
        fn dispatch_async_f(
            queue: *mut c_void,
            context: *mut c_void,
            work: unsafe extern "C" fn(*mut c_void),
        );
    }

    fn finish(result: Result<String, ()>) {
        if let Ok(mut state) = STATE.lock() {
            state.open = false;
            state.result = Some(result);
        }
    }

    #[allow(deprecated)]
    unsafe extern "C" fn show_prompt(context: *mut c_void) {
        let request = unsafe { Box::from_raw(context.cast::<Request>()) };
        let Some(mtm) = MainThreadMarker::new() else {
            finish(Err(()));
            return;
        };
        let app = UIApplication::sharedApplication(mtm);
        let Some(root) = app.keyWindow().and_then(|window| window.rootViewController()) else {
            finish(Err(()));
            return;
        };
        let alert = UIAlertController::alertControllerWithTitle_message_preferredStyle(
            Some(&NSString::from_str(&request.title)),
            None,
            UIAlertControllerStyle::Alert,
            mtm,
        );
        alert.addTextFieldWithConfigurationHandler(None);
        let Some(field) = alert.textFields().and_then(|fields| fields.firstObject()) else {
            finish(Err(()));
            return;
        };
        field.setText(Some(&NSString::from_str(&request.initial)));
        field.setPlaceholder(Some(&NSString::from_str("请输入")));
        let field_for_ok = field;

        let ok = RcBlock::new(move |_action: NonNull<UIAlertAction>| {
            let text = field_for_ok
                .text()
                .map(|value| value.to_string())
                .unwrap_or_default();
            finish(Ok(text));
        });
        let ok_action = UIAlertAction::actionWithTitle_style_handler(
            Some(&NSString::from_str("确定")),
            UIAlertActionStyle::Default,
            Some(&ok),
            mtm,
        );
        alert.addAction(&ok_action);

        let cancel = RcBlock::new(move |_action: NonNull<UIAlertAction>| finish(Err(())));
        let cancel_action = UIAlertAction::actionWithTitle_style_handler(
            Some(&NSString::from_str("取消")),
            UIAlertActionStyle::Cancel,
            Some(&cancel),
            mtm,
        );
        alert.addAction(&cancel_action);
        root.presentViewController_animated_completion(&alert, true, None);
    }

    pub fn begin_text_input(
        title: &str,
        initial: &str,
        _max_chars: usize,
        _multiline: bool,
    ) -> bool {
        let Ok(mut state) = STATE.lock() else {
            return false;
        };
        if state.open {
            return false;
        }
        state.open = true;
        state.result = None;
        drop(state);
        let request = Box::new(Request {
            title: title.to_owned(),
            initial: initial.to_owned(),
        });
        // UIKit must be touched on the main thread. Miniquad runs the game
        // loop on its own thread on iOS, so dispatch the prompt construction.
        unsafe {
            dispatch_async_f(
                dispatch_get_main_queue(),
                Box::into_raw(request).cast::<c_void>(),
                show_prompt,
            );
        }
        true
    }

    pub fn poll_text_input() -> Option<TextResult> {
        let mut state = STATE.lock().ok()?;
        match state.result.take()? {
            Ok(text) => Some(TextResult::Text(text)),
            Err(()) => Some(TextResult::Cancelled),
        }
    }

    pub fn is_text_input_open() -> bool {
        STATE.lock().map(|state| state.open).unwrap_or(false)
    }

    pub fn cancel_text_input() {
        if let Ok(mut state) = STATE.lock() {
            if state.open {
                state.open = false;
                state.result = Some(Err(()));
            }
        }
    }
}

pub use imp::{begin_text_input, cancel_text_input, is_text_input_open, poll_text_input};
