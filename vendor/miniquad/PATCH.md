# OpPhilon local Miniquad patch

This directory is a vendored copy of `miniquad` 0.4.11 (MIT OR Apache-2.0),
selected by `[patch.crates-io]` in the project's `Cargo.toml`.

The only behavioral change is in `src/native/ios.rs`:

- iOS touch callbacks now iterate over the `touches` (changed touches) set
  supplied by UIKit instead of `event.allTouches`.
- Touches cancelled by the system now use UIKit's real
  `touchesCancelled:withEvent:` selector.

Upstream reported every active touch with the current callback's phase, so a
finger lifting could send `Ended` for other held fingers and touching another
finger could re-send `Started` for existing fingers. That broke multi-touch
judgement. All other Miniquad files are unchanged from the crate published at
version 0.4.11.
