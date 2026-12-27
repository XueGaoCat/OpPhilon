package TARGET_PACKAGE_NAME;

import android.app.Activity;
import android.content.ClipData;
import android.content.ContentResolver;
import android.content.Intent;
import android.database.Cursor;
import android.net.Uri;
import android.provider.OpenableColumns;
import org.json.JSONArray;
import org.json.JSONObject;

import java.io.File;
import java.io.FileOutputStream;
import java.io.InputStream;
import java.util.ArrayList;
import java.util.Arrays;
import java.util.HashSet;
import java.util.LinkedHashSet;
import java.util.Locale;
import java.util.Set;

/** Use a read grant only for documents the player explicitly picked. */
final class MobileDocuments {
    private static final int REQUEST = 0x4F50;
    private static volatile String result;
    private static MobileDocuments pending;
    private final File folder;
    private final Set<String> extensions;
    private final boolean multi;

    private MobileDocuments(String directory, String types, boolean multi) {
        this.folder = new File(directory);
        this.extensions = new HashSet<>(Arrays.asList(types.split(",")));
        this.multi = multi;
    }

    static synchronized boolean open(Activity owner, String directory, String types, boolean multi) {
        if (pending != null || owner.isFinishing()) return false;
        pending = new MobileDocuments(directory, types, multi);
        result = null;
        owner.runOnUiThread(() -> {
            Intent open = new Intent(Intent.ACTION_OPEN_DOCUMENT);
            open.addCategory(Intent.CATEGORY_OPENABLE);
            // PEZ, PEC and RESPACK files often have no registered MIME type.
            open.setType("*/*");
            open.putExtra(Intent.EXTRA_ALLOW_MULTIPLE, multi);
            open.addFlags(Intent.FLAG_GRANT_READ_URI_PERMISSION);
            try {
                owner.startActivityForResult(open, REQUEST);
            } catch (RuntimeException e) {
                finish(JSONObject.quote("无法打开系统文件选择器，请使用应用内的文件夹。"));
            }
        });
        return true;
    }

    private static synchronized void finish(String response) {
        result = response;
        pending = null;
    }

    static synchronized String take() {
        String value = result;
        result = null;
        return value;
    }

    static boolean onResult(Activity owner, int request, int code, Intent data) {
        if (request != REQUEST) return false;
        final MobileDocuments job;
        synchronized (MobileDocuments.class) { job = pending; }
        if (job == null) return true;
        if (code != Activity.RESULT_OK || data == null) {
            finish("[]");
            return true;
        }
        LinkedHashSet<Uri> selected = new LinkedHashSet<>();
        if (data.getData() != null) selected.add(data.getData());
        ClipData clip = data.getClipData();
        if (clip != null) {
            for (int i = 0; i < clip.getItemCount(); ++i) {
                Uri uri = clip.getItemAt(i).getUri();
                if (uri != null) selected.add(uri);
            }
        }
        ContentResolver resolver = owner.getApplicationContext().getContentResolver();
        new Thread(() -> job.copy(resolver, selected), "OpPhilon-Import").start();
        return true;
    }

    private String name(ContentResolver resolver, Uri uri) throws Exception {
        if (!ContentResolver.SCHEME_CONTENT.equals(uri.getScheme())) {
            throw new Exception("无法读取此文件来源。");
        }
        String display = null;
        try (Cursor c = resolver.query(uri, new String[]{OpenableColumns.DISPLAY_NAME}, null, null, null)) {
            if (c != null && c.moveToFirst()) display = c.getString(0);
        }
        if (display == null || display.startsWith(".") || display.indexOf('/') >= 0
                || display.indexOf('\\') >= 0 || display.indexOf(0) >= 0) {
            throw new Exception("文件名无效，请先将文件保存到本机。");
        }
        int dot = display.lastIndexOf('.');
        if (dot < 1 || !extensions.contains(display.substring(dot + 1).toLowerCase(Locale.ROOT))) {
            throw new Exception("不支持此文件格式  " + display);
        }
        return display;
    }

    private void copy(ContentResolver resolver, Set<Uri> selected) {
        ArrayList<File> created = new ArrayList<>();
        try {
            if (!folder.isDirectory() && !folder.mkdirs()) throw new Exception("无法创建导入文件夹");
            ArrayList<String> names = new ArrayList<>();
            boolean related = false;
            HashSet<String> unique = new HashSet<>();
            for (Uri uri : selected) {
                String name = name(resolver, uri);
                if (!unique.add(name.toLowerCase(Locale.ROOT))) throw new Exception("请分批选择同名文件。");
                names.add(name);
                String ext = name.substring(name.lastIndexOf('.') + 1).toLowerCase(Locale.ROOT);
                related |= !"zip".equals(ext) && !"pez".equals(ext);
                if (!multi) break;
            }
            // Keep related files together, with the names referenced by the chart.
            File destination = folder;
            if (related && names.size() > 1 && folder.getName().equals("Charts")) {
                destination = new File(folder, "Import-" + System.currentTimeMillis());
                if (!destination.mkdir()) throw new Exception("无法创建导入子目录");
                created.add(destination);
            }
            JSONArray paths = new JSONArray();
            byte[] buf = new byte[128 * 1024];
            int pos = 0;
            for (Uri uri : selected) {
                String name = names.get(pos++);
                int dot = name.lastIndexOf('.');
                File file = new File(destination, name);
                for (int suffix = 2; !file.createNewFile(); ++suffix) {
                    file = new File(destination, name.substring(0, dot) + " (" + suffix + ")" + name.substring(dot));
                }
                created.add(file);
                try (InputStream input = resolver.openInputStream(uri);
                     FileOutputStream output = new FileOutputStream(file)) {
                    if (input == null) throw new Exception("无法读取文件");
                    int count;
                    while ((count = input.read(buf)) != -1) output.write(buf, 0, count);
                }
                paths.put(file.getAbsolutePath());
                if (!multi) break;
            }
            finish(paths.toString());
        } catch (Exception e) {
            for (int i = created.size() - 1; i >= 0; --i) created.get(i).delete();
            finish(JSONObject.quote("导入失败  " + e.getMessage()));
        }
    }
}
