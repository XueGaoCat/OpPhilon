//! Platform bridge for mobile text input, file imports and gameplay safe areas.
//!
//! Macroquad renders into a `SurfaceView`/`CAMetalLayer`, so the in-game
//! character queue is not a reliable replacement for a real soft keyboard.
//! Mobile builds ask the platform for a native prompt instead. The game keeps
//! polling the result and stays fully in charge of saving the profile.

pub(crate) mod inbox;
#[cfg(any(test,target_os="android",target_os="ios"))]
pub(crate) mod documents;

/// Android's emulated storage can keep the old FUSE path for a child of a
/// renamed directory. A stat can succeed while open still returns ENOENT.
/// Finish publication on the import worker before anyone consumes the files.
pub(crate) fn publish_dir(from:&std::path::Path,to:&std::path::Path)->std::io::Result<()>{
    #[cfg(target_os="android")]
    let expected=publication::relative_files(from)?;
    std::fs::rename(from,to)?;
    #[cfg(target_os="android")]
    if let Err(e)=publication::verify(to,expected){
        std::fs::rename(to,from)?;
        return Err(e);
    }
    Ok(())
}

#[cfg(any(test,target_os="android"))]
mod publication;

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

    pub fn safe_insets()->[f32;4]{[0.;4]}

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

    pub(super) fn with_env<T>(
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
    pub(super) fn activity<'local>(env: &mut jni::Env<'local>) -> jni::errors::Result<JObject<'local>> {
        let raw = unsafe { ACTIVITY };
        if raw.is_null() {
            return Err(jni::errors::Error::NullPtr("android activity"));
        }
        // SAFETY: Miniquad stores a global reference in ACTIVITY during
        // Activity.onCreate and keeps it until the Activity is destroyed.
        Ok(unsafe { JObject::from_raw(env, raw as jni::sys::jobject) })
    }

    pub fn safe_insets()->[f32;4]{
        // Read the fractions prepared on the UI thread, one coherent sample
        // for all four sides. No SurfaceView calls on the render thread.
        let value=with_env(|env|{
            let activity=activity(env)?;
            env.call_method(&activity,jni_str!("mobileSafeInsets"),jni_sig!("()J"),&[])?.j()
        }).unwrap_or(0) as u64;
        std::array::from_fn(|i|((value>>(16*i))&0xffff) as f32/10000.)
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
    use dispatch2::DispatchQueue;
    use std::ptr::NonNull;
    use std::sync::Mutex;

    struct State {
        open: bool,
        result: Option<Result<String, ()>>,
    }
    static STATE: Mutex<State> = Mutex::new(State { open: false, result: None });
    static INSETS:Mutex<[f32;4]>=Mutex::new([0.;4]);

    #[allow(deprecated)]
    fn update_insets(mtm:MainThreadMarker){
        let app=UIApplication::sharedApplication(mtm);
        let Some(window)=app.keyWindow()else{return;};
        let Some(controller)=window.rootViewController()else{return;};
        let Some(view)=controller.view()else{return;};
        let size=view.bounds().size;
        if size.width<=0.||size.height<=0.{return;}
        let safe=view.safeAreaInsets();
        if let Ok(mut sample)=INSETS.lock(){
            *sample=[(safe.left/size.width) as f32,(safe.top/size.height) as f32,
                (safe.right/size.width) as f32,(safe.bottom/size.height) as f32];
        }
    }

    pub fn safe_insets()->[f32;4]{
        if let Some(mtm)=MainThreadMarker::new(){
            update_insets(mtm);
        }else{
            DispatchQueue::main().exec_async(||{
                if let Some(mtm)=MainThreadMarker::new(){update_insets(mtm);}
            });
        }
        INSETS.lock().map(|v|*v).unwrap_or_default()
    }

    struct Request {
        title: String,
        initial: String,
    }

    fn finish(result: Result<String, ()>) {
        if let Ok(mut state) = STATE.lock() {
            state.open = false;
            state.result = Some(result);
        }
    }

    #[allow(deprecated)]
    fn show_prompt(request: Request) {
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
        let request = Request {
            title: title.to_owned(),
            initial: initial.to_owned(),
        };
        // UIKit must be touched on the main thread. Miniquad runs the game
        // loop on its own thread on iOS, so dispatch the prompt construction.
        DispatchQueue::main().exec_async(move || show_prompt(request));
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

pub use imp::{begin_text_input, cancel_text_input, is_text_input_open, poll_text_input, safe_insets};
