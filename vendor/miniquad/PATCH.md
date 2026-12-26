# OpPhilon local Miniquad patch

This directory is a vendored copy of `miniquad` 0.4.11 (MIT OR Apache-2.0),
selected by `[patch.crates-io]` in the project's `Cargo.toml`.

The behavioral changes are in `src/native/ios.rs`,
`src/native/android.rs` and `java/MainActivity.java`:

- iOS touch callbacks now iterate over the `touches` (changed touches) set
  supplied by UIKit instead of `event.allTouches`.
- Each new iOS touch gets a monotonic ID instead of a raw `UITouch` pointer.
  UIKit can recycle a pointer immediately, which made a quick Tap/Hold press
  collide with the previous touch's cached ID and get ignored.
- Touches cancelled by the system now use UIKit's real
  `touchesCancelled:withEvent:` selector.
- The iOS view controller hides the status bar/Home indicator and defers
  system edge gestures, so a held gameplay touch is not cancelled by the
  Home/Control Center gesture.
- The Metal view enables multiple touch as well; the OpenGL view already did.

Android:

- Each Android pointer gets a monotonic ID. Android reuses pointer IDs
  aggressively (single touch is always ID 0), which broke Tap/Hold press
  tracking for rapid touches.
- Android 11+ now actually hides the system bars through
  `WindowInsetsController`, re-applies immersive mode when the window regains
  focus, and excludes game edge areas from system gestures on Android 10+.

Upstream reported every active touch with the current callback's phase, so a
finger lifting could send `Ended` for other held fingers and touching another
finger could re-send `Started` for existing fingers. That broke multi-touch
judgement. Other Miniquad files are unchanged from the crate published at
version 0.4.11.
