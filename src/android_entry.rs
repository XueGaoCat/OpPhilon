//! Bridge from Miniquad's Java Activity to the shared Rust app.
use macroquad::miniquad::native::android::ndk_sys::{self, JNIEnv, JavaVM, jint, jobject};
use std::{ffi::c_void, sync::OnceLock};

unsafe extern "C" {
    fn jni_on_load(vm: *mut c_void);
    fn Java_quad_1native_QuadNative_activityOnCreate(env: *mut JNIEnv, class: jobject, activity: jobject);
    fn Java_quad_1native_QuadNative_activityOnResume(env: *mut JNIEnv, class: jobject);
    fn Java_quad_1native_QuadNative_activityOnPause(env: *mut JNIEnv, class: jobject);
    fn Java_quad_1native_QuadNative_activityOnDestroy(env: *mut JNIEnv, class: jobject);
    fn Java_quad_1native_QuadNative_surfaceOnSurfaceCreated(env: *mut JNIEnv, class: jobject, surface: jobject);
    fn Java_quad_1native_QuadNative_surfaceOnSurfaceDestroyed(env: *mut JNIEnv, class: jobject);
    fn Java_quad_1native_QuadNative_surfaceOnSurfaceChanged(env: *mut JNIEnv, class: jobject, surface: jobject, w: jint, h: jint);
    fn Java_quad_1native_QuadNative_surfaceOnTouch(env: *mut JNIEnv, class: jobject, id: jint, phase: jint, x: f32, y: f32);
    fn Java_quad_1native_QuadNative_surfaceOnKeyDown(env: *mut JNIEnv, class: jobject, key: jint);
    fn Java_quad_1native_QuadNative_surfaceOnKeyUp(env: *mut JNIEnv, class: jobject, key: jint);
    fn Java_quad_1native_QuadNative_surfaceOnCharacter(env: *mut JNIEnv, class: jobject, ch: jint);
}

// Miniquad 0.4.11 declares surfaceOnSurfaceDestroyed(Surface) in Java, but
// its Rust callback only consumes the two implicit JNI arguments. Register
// the Java descriptor exactly and discard the unused Surface at this boundary.
unsafe extern "system" fn surface_destroyed(
    env: *mut JNIEnv,
    class: jobject,
    _surface: jobject,
) {
    unsafe { Java_quad_1native_QuadNative_surfaceOnSurfaceDestroyed(env, class) }
}

// Rust cdylibs need not export JNI symbols defined in dependencies. Register
// them from this crate's bootstrap instead of depending on linker visibility.
#[unsafe(no_mangle)]
unsafe extern "system" fn Java_quad_1native_QuadNative_init(env: *mut JNIEnv, class: jobject, context: jobject) -> jint {
    macro_rules! method {
        ($method:expr, $sig:expr, $function:ident) => {
            ndk_sys::JNINativeMethod {
                name: $method.as_ptr().cast_mut(),
                signature: $sig.as_ptr().cast_mut(),
                fnPtr: $function as *mut c_void,
            }
        };
    }
    let methods = [
        method!(c"activityOnCreate", c"(Ljava/lang/Object;)V", Java_quad_1native_QuadNative_activityOnCreate),
        method!(c"activityOnResume", c"()V", Java_quad_1native_QuadNative_activityOnResume),
        method!(c"activityOnPause", c"()V", Java_quad_1native_QuadNative_activityOnPause),
        method!(c"activityOnDestroy", c"()V", Java_quad_1native_QuadNative_activityOnDestroy),
        method!(c"surfaceOnSurfaceCreated", c"(Landroid/view/Surface;)V", Java_quad_1native_QuadNative_surfaceOnSurfaceCreated),
        method!(c"surfaceOnSurfaceDestroyed", c"(Landroid/view/Surface;)V", surface_destroyed),
        method!(c"surfaceOnSurfaceChanged", c"(Landroid/view/Surface;II)V", Java_quad_1native_QuadNative_surfaceOnSurfaceChanged),
        method!(c"surfaceOnTouch", c"(IIFF)V", Java_quad_1native_QuadNative_surfaceOnTouch),
        method!(c"surfaceOnKeyDown", c"(I)V", Java_quad_1native_QuadNative_surfaceOnKeyDown),
        method!(c"surfaceOnKeyUp", c"(I)V", Java_quad_1native_QuadNative_surfaceOnKeyUp),
        method!(c"surfaceOnCharacter", c"(I)V", Java_quad_1native_QuadNative_surfaceOnCharacter),
    ];
    static CONTEXT: OnceLock<jint> = OnceLock::new();
    // The Java caller provides valid JNI references on its Activity thread;
    // the registered signatures match the pinned Miniquad Java sources.
    unsafe {
        let api = &**env;
        let mut vm: *mut JavaVM = std::ptr::null_mut();
        let result = api.GetJavaVM.unwrap()(env, &mut vm);
        if result != 0 { return result; }
        let result = api.RegisterNatives.unwrap()(env, class, methods.as_ptr(), methods.len() as jint);
        if result != 0 { return result; }
        jni_on_load(vm.cast());
        *CONTEXT.get_or_init(|| {
            // Retain the Application context for process-wide CPAL and file access.
            let global = api.NewGlobalRef.unwrap()(env, context);
            if global.is_null() { return -1; }
            ndk_context::initialize_android_context(vm.cast(), global.cast());
            0
        })
    }
}

#[unsafe(no_mangle)]
extern "C" fn quad_main() {
    crate::run();
}
