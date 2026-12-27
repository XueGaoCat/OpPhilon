package TARGET_PACKAGE_NAME;

import android.app.Activity;
import android.app.AlertDialog;
import android.os.Build;
import android.text.InputFilter;
import android.text.InputType;
import android.view.View;
import android.view.WindowInsets;
import android.view.WindowManager;
import android.widget.EditText;

/**
 * Native text prompt used by the mobile build.
 *
 * Macroquad's SurfaceView does not provide an editable InputConnection, so the
 * soft keyboard cannot type into the in-game text fields directly. An
 * AlertDialog with a real EditText gives the platform IME a text editor and
 * returns the result to Rust through lightweight polling.
 */
public final class MobileUi {
    private static final int INPUT_OK = 1;
    private static final int INPUT_CANCEL = 2;

    private static volatile int inputState = 0;
    private static volatile String inputText = "";
    private static volatile boolean inputOpen = false;
    private static Activity activity;
    private static AlertDialog inputDialog;
    private static volatile long safeInsets;

    private MobileUi() {}

    public static void bind(Activity value, final View surface) {
        activity = value;
        safeInsets = 0;
        if (Build.VERSION.SDK_INT >= 23) {
            surface.addOnLayoutChangeListener((v,l,t,r,b,ol,ot,or,ob) -> updateInsets(v));
            surface.setOnApplyWindowInsetsListener((v, insets) -> {
                // Layout may still reflect the previous orientation.
                v.post(() -> updateInsets(v));
                return insets;
            });
        }
    }

    private static long fraction(int pixels, int size) {
        return Math.min(2500L, Math.round(Math.max(0, pixels) * 10000.0 / size));
    }

    private static void updateInsets(View surface) {
        if (Build.VERSION.SDK_INT < 23 || surface.getWidth() <= 0 || surface.getHeight() <= 0) return;
        WindowInsets insets = surface.getRootWindowInsets();
        if (insets == null) return;
        int l=0, t=0, r=0, b=0;
        if (Build.VERSION.SDK_INT >= 30) {
            android.graphics.Insets safe = insets.getInsets(WindowInsets.Type.displayCutout()
                    | WindowInsets.Type.mandatorySystemGestures() | WindowInsets.Type.systemBars());
            l=safe.left; t=safe.top; r=safe.right; b=safe.bottom;
        } else {
            l=insets.getSystemWindowInsetLeft();
            t=insets.getSystemWindowInsetTop();
            r=insets.getSystemWindowInsetRight();
            b=insets.getSystemWindowInsetBottom();
            if (Build.VERSION.SDK_INT >= 28 && insets.getDisplayCutout() != null) {
                android.view.DisplayCutout cutout = insets.getDisplayCutout();
                l=Math.max(l, cutout.getSafeInsetLeft());
                t=Math.max(t, cutout.getSafeInsetTop());
                r=Math.max(r, cutout.getSafeInsetRight());
                b=Math.max(b, cutout.getSafeInsetBottom());
            }
            if (Build.VERSION.SDK_INT >= 29) {
                android.graphics.Insets gestures = insets.getMandatorySystemGestureInsets();
                l=Math.max(l,gestures.left); t=Math.max(t,gestures.top);
                r=Math.max(r,gestures.right); b=Math.max(b,gestures.bottom);
            }
        }
        // Miniquad may already have padded the SurfaceView for system bars.
        // Only the area still covered inside the actual surface is unsafe.
        int[] pos = new int[2];
        surface.getLocationInWindow(pos);
        int w=surface.getWidth(), h=surface.getHeight();
        int dx=surface.getRootView().getWidth()-pos[0]-w;
        int dy=surface.getRootView().getHeight()-pos[1]-h;
        safeInsets = fraction(l-pos[0],w) | (fraction(t-pos[1],h) << 16)
                | (fraction(r-dx,w) << 32) | (fraction(b-dy,h) << 48);
    }

    public static long safeInsets() { return safeInsets; }

    public static void openInput(
            final String title,
            final String initial,
            final int maxLength,
            final boolean multiline) {
        final Activity owner = activity;
        if (owner == null) {
            inputState = INPUT_CANCEL;
            return;
        }
        owner.runOnUiThread(new Runnable() {
            @Override
            public void run() {
                if (inputDialog != null && inputDialog.isShowing()) {
                    inputDialog.dismiss();
                }
                inputState = 0;
                inputText = initial == null ? "" : initial;
                inputOpen = true;

                final EditText edit = new EditText(owner);
                edit.setText(inputText);
                edit.setSelection(edit.getText().length());
                int type = InputType.TYPE_CLASS_TEXT;
                if (multiline) {
                    edit.setSingleLine(false);
                    type |= InputType.TYPE_TEXT_FLAG_MULTI_LINE
                            | InputType.TYPE_TEXT_FLAG_CAP_SENTENCES;
                } else {
                    edit.setSingleLine(true);
                    type |= InputType.TYPE_TEXT_FLAG_CAP_SENTENCES;
                }
                edit.setInputType(type);
                if (maxLength > 0) {
                    edit.setFilters(new InputFilter[] { new InputFilter.LengthFilter(maxLength) });
                }

                inputDialog = new AlertDialog.Builder(owner)
                        .setTitle(title)
                        .setView(edit)
                        .setPositiveButton("确定", (dialog, which) -> {
                            inputText = edit.getText().toString();
                            inputState = INPUT_OK;
                            inputOpen = false;
                        })
                        .setNegativeButton("取消", (dialog, which) -> {
                            inputState = INPUT_CANCEL;
                            inputOpen = false;
                        })
                        .setOnCancelListener(dialog -> {
                            inputState = INPUT_CANCEL;
                            inputOpen = false;
                        })
                        .create();
                inputDialog.show();
                if (inputDialog.getWindow() != null) {
                    inputDialog.getWindow().setSoftInputMode(
                            WindowManager.LayoutParams.SOFT_INPUT_STATE_ALWAYS_VISIBLE);
                }
                edit.requestFocus();
            }
        });
    }

    public static int takeInputState() {
        int state = inputState;
        if (state != 0) {
            inputState = 0;
        }
        return state;
    }

    public static String takeInputText() {
        return inputText;
    }

    public static boolean isInputOpen() {
        return inputOpen;
    }

    public static void closeInput() {
        final Activity owner = activity;
        if (owner == null) {
            inputOpen = false;
            inputState = INPUT_CANCEL;
            return;
        }
        owner.runOnUiThread(new Runnable() {
            @Override
            public void run() {
                if (inputDialog != null && inputDialog.isShowing()) {
                    inputDialog.cancel();
                }
                inputOpen = false;
                inputState = INPUT_CANCEL;
            }
        });
    }
}
