package TARGET_PACKAGE_NAME;

import android.app.Activity;
import android.app.AlertDialog;
import android.text.InputFilter;
import android.text.InputType;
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

    private MobileUi() {}

    public static void bind(Activity value) {
        activity = value;
    }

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
