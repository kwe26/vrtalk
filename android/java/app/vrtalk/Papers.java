package app.vrtalk;

import android.app.Activity;
import android.content.ActivityNotFoundException;
import android.content.ClipData;
import android.content.ClipboardManager;
import android.content.Context;
import android.content.Intent;
import android.database.Cursor;
import android.graphics.Bitmap;
import android.graphics.Color;
import android.graphics.ImageDecoder;
import android.net.Uri;
import android.os.Handler;
import android.os.Looper;
import android.provider.MediaStore;
import android.provider.OpenableColumns;
import android.text.Editable;
import android.text.TextUtils;
import android.text.TextWatcher;
import android.view.Gravity;
import android.view.View;
import android.widget.EditText;
import android.widget.ImageView;
import android.widget.LinearLayout;
import android.widget.ProgressBar;
import android.widget.ScrollView;
import android.widget.TextView;
import java.io.File;
import java.io.FileOutputStream;
import java.io.IOException;
import java.io.InputStream;
import java.io.OutputStream;
import org.json.JSONArray;
import org.json.JSONObject;

/** The document card over the message bar. What it shows is decided in Rust: see src/documents.rs. */
final class Papers extends LinearLayout {
    static final int CAMERA = 81, UPLOAD = 82, SAVE = 83;
    private static final long MOST = 95L << 20;
    private static final String[][] TOOLS = {
        {"parse", "Parse", "Turn a PDF or photo into clean text"},
        {"extract", "Extract", "Pull out the details you name"},
        {"split", "Split", "Break one big file into its documents"},
        {"classify", "Classify", "Find out what kind of document it is"},
        {"translate", "Translate", "Translate it, keeping the layout"},
    };
    private static final int[] ICONS = {R.drawable.tool_parse, R.drawable.tool_extract, R.drawable.tool_split, R.drawable.tool_classify, R.drawable.tool_translate};
    private static final int[] TINTS = {0xFFFFF1E9, 0xFFE6EEFE, 0xFFE0F1DA, 0xFFFDE7F0, 0xFFFEF5DE};

    private final MainActivity home;
    private final Handler main = new Handler(Looper.getMainLooper());
    private String[] save;
    private TextView note;
    private TextView progress;
    private String step = "";

    Papers(MainActivity home) {
        super(home);
        this.home = home;
        setOrientation(VERTICAL);
        setBackground(home.shape(Color.WHITE, 20));
        setElevation(home.dp(6));
        setPadding(home.dp(16), home.dp(12), home.dp(16), home.dp(14));
        setClickable(true);
        setVisibility(GONE);
    }

    private static int number(String tool) {
        for (int i = 0; i < TOOLS.length; i++) if (TOOLS[i][0].equals(tool)) return i;
        return -1;
    }

    private void tell(String what, String value) { Native.choose("doc-" + what, value); }

    private ImageView icon(int i, int size) {
        ImageView v = new ImageView(home);
        v.setImageResource(ICONS[i]);
        v.setBackground(home.shape(TINTS[i], 10));
        int inside = home.dp(size / 4.5f);
        v.setPadding(inside, inside, inside, inside);
        v.setLayoutParams(new LayoutParams(home.dp(size), home.dp(size)));
        return v;
    }

    private LayoutParams below(int gap) {
        LayoutParams at = new LayoutParams(-1, -2);
        at.topMargin = home.dp(gap);
        return at;
    }

    private Rows row() { return new Rows(home, home.dp(8)); }

    /** Null closes it. */
    void show(JSONObject card) {
        String now = card == null ? "" : card.optString("step");
        // The progress alone changes often; the rest stays as it is.
        if (now.equals("working") && step.equals(now) && progress != null) {
            progress.setText(card.optString("text"));
            return;
        }
        step = now;
        removeAllViews();
        progress = note = null;
        save = null;
        setVisibility(card == null ? GONE : VISIBLE);
        if (card == null) return;
        String tool = card.isNull("tool") ? "" : card.optString("tool");

        LinearLayout top = new LinearLayout(home);
        top.setGravity(Gravity.CENTER_VERTICAL);
        if (number(tool) >= 0 && !now.equals("what")) top.addView(icon(number(tool), 32));
        TextView heading = home.text(card.optString("heading"), 17, MainActivity.INK);
        heading.setPadding(top.getChildCount() > 0 ? home.dp(10) : 0, 0, home.dp(8), 0);
        top.addView(heading, new LayoutParams(0, -2, 1));
        if (now.equals("where")) top.addView(home.chip("Change", false, () -> tell("back", "")));
        View close = home.round(R.drawable.close, Color.WHITE, MainActivity.MUTED, now.equals("working") ? "Stop" : "Close");
        close.setOnClickListener(v -> tell("close", ""));
        top.addView(close, new LayoutParams(home.dp(44), home.dp(44)));
        addView(top);

        switch (now) {
            case "what":
                for (int i = 0; i < TOOLS.length; i++) addView(tool(i));
                break;
            case "where":
                where(card, tool);
                break;
            case "camera": {
                Rows buttons = row();
                boolean taken = card.optInt("pages") > 0;
                if (taken) buttons.addView(home.chip("Done", true, () -> tell("done", "")));
                buttons.addView(home.chip(taken ? "Add a page" : "Open the camera", !taken, this::openCamera));
                if (!taken) buttons.addView(home.chip("Back", false, () -> tell("nothing", "")));
                addView(buttons, below(8));
                break;
            }
            case "working": {
                LinearLayout line = new LinearLayout(home);
                line.setGravity(Gravity.CENTER_VERTICAL);
                line.addView(new ProgressBar(home), new LayoutParams(home.dp(24), home.dp(24)));
                progress = home.text(card.optString("text"), 14, MainActivity.MUTED);
                progress.setPadding(home.dp(12), 0, 0, 0);
                line.addView(progress);
                addView(line, below(4));
                break;
            }
            case "failed":
                addView(home.text(card.optString("text"), 14, MainActivity.DANGER));
                Rows again = row();
                again.addView(home.chip("Try again", true, () -> tell("again", "")));
                addView(again, below(10));
                break;
            default:
                done(card);
        }
    }

    private View tool(int i) {
        LinearLayout line = new LinearLayout(home);
        line.setGravity(Gravity.CENTER_VERTICAL);
        line.setPadding(0, home.dp(5), 0, home.dp(5));
        line.setBackground(home.pressed(Color.WHITE, 12));
        line.addView(icon(i, 42));
        LinearLayout words = new LinearLayout(home);
        words.setOrientation(VERTICAL);
        words.setPadding(home.dp(12), 0, 0, 0);
        words.addView(home.text(TOOLS[i][1], 15, MainActivity.INK));
        words.addView(home.text(TOOLS[i][2], 13, MainActivity.MUTED));
        line.addView(words);
        line.setOnClickListener(v -> tell("tool", TOOLS[i][0]));
        return line;
    }

    private void where(JSONObject card, String tool) {
        if (!card.isNull("hint")) {
            EditText field = home.field(card.optString("hint"), android.text.InputType.TYPE_CLASS_TEXT);
            field.setTextSize(14);
            field.setText(card.optString("details"));
            field.addTextChangedListener(new TextWatcher() {
                @Override public void beforeTextChanged(CharSequence s, int a, int b, int c) {}
                @Override public void onTextChanged(CharSequence s, int a, int b, int c) {}
                @Override public void afterTextChanged(Editable s) { tell("details", s.toString()); }
            });
            addView(field, below(8));
        }
        boolean translate = tool.equals("translate"), has = card.optBoolean("has");
        if (translate) {
            addView(home.text("Translate into", 13, MainActivity.MUTED), below(4));
            Rows tongues = row();
            for (String[] one : MainActivity.LANGUAGES) {
                tongues.addView(home.chip(one[1], one[0].equals(card.optString("language")), () -> tell("language", one[0])));
            }
            ScrollView scroll = new Limited(home, home.dp(190));
            scroll.addView(tongues);
            addView(scroll, below(6));
        }
        if (has) {
            Rows buttons = row();
            if (!translate || !card.isNull("language")) buttons.addView(home.chip("Start", true, () -> tell("start", "")));
            buttons.addView(home.chip("Use another document", false, () -> tell("another", "")));
            addView(buttons, below(10));
            return;
        }
        LinearLayout both = new LinearLayout(home);
        both.addView(big("Camera", R.drawable.camera, () -> tell("camera", "")), new LayoutParams(0, home.dp(76), 1));
        LayoutParams beside = new LayoutParams(0, home.dp(76), 1);
        beside.leftMargin = home.dp(10);
        both.addView(big("Upload", R.drawable.upload, () -> tell("upload", "")), beside);
        addView(both, below(10));
        addView(home.text("PDF, JPG, PNG, TIFF or Word. It is sent to Sarvam.", 12, MainActivity.MUTED), below(8));
    }

    private View big(String name, int picture, Runnable run) {
        LinearLayout b = new LinearLayout(home);
        b.setOrientation(VERTICAL);
        b.setGravity(Gravity.CENTER);
        b.setBackground(home.pressed(MainActivity.ACCENT, 16));
        ImageView icon = new ImageView(home);
        icon.setImageResource(picture);
        icon.setColorFilter(Color.WHITE);
        b.addView(icon, new LayoutParams(home.dp(26), home.dp(26)));
        b.addView(home.text(name, 15, Color.WHITE));
        b.setContentDescription(name);
        b.setOnClickListener(v -> run.run());
        return b;
    }

    private void done(JSONObject card) {
        ScrollView scroll = new Limited(home, home.dp(220));
        TextView all = home.text(card.optString("text"), 14, MainActivity.INK);
        all.setTextIsSelectable(true);
        scroll.addView(all);
        addView(scroll, below(4));
        JSONArray file = card.optJSONArray("save");
        Rows buttons = row();
        if (file != null) {
            save = new String[] {file.optString(0), file.optString(1)};
            buttons.addView(home.chip("Save", true, this::askWhere));
        }
        buttons.addView(home.chip("Copy", false, () -> {
            ((ClipboardManager) home.getSystemService(Context.CLIPBOARD_SERVICE)).setPrimaryClip(ClipData.newPlainText("Document", Native.documentText()));
            note.setText("Copied.");
        }));
        buttons.addView(home.chip("Do more with it", false, () -> tell("more", "")));
        addView(buttons, below(10));
        note = home.text("", 13, MainActivity.MUTED);
        addView(note);
    }

    // ---- The camera, the user's files and saving

    private boolean ask(Intent intent, int what) {
        try {
            home.startActivityForResult(intent, what);
            return true;
        } catch (ActivityNotFoundException | SecurityException e) {
            return false;
        }
    }

    void open(String what) {
        home.hideKeyboard();
        if (what.equals("camera")) {
            openCamera();
            return;
        }
        Intent choose = new Intent(Intent.ACTION_OPEN_DOCUMENT).addCategory(Intent.CATEGORY_OPENABLE).setType("*/*")
                .putExtra(Intent.EXTRA_MIME_TYPES, new String[] {"application/pdf", "image/*",
                        "application/vnd.openxmlformats-officedocument.wordprocessingml.document"});
        if (!ask(choose, UPLOAD)) {
            tell("nothing", "");
            home.trouble("This phone has no app for choosing files.");
        }
    }

    private void openCamera() {
        Photos.file(home).delete();
        Intent photo = new Intent(MediaStore.ACTION_IMAGE_CAPTURE).putExtra(MediaStore.EXTRA_OUTPUT, Photos.PAGE)
                .addFlags(Intent.FLAG_GRANT_WRITE_URI_PERMISSION | Intent.FLAG_GRANT_READ_URI_PERMISSION);
        photo.setClipData(ClipData.newRawUri("", Photos.PAGE));
        if (!ask(photo, CAMERA)) {
            tell("nothing", "");
            home.trouble("This phone has no camera app that Ume can open.");
        }
    }

    private void askWhere() {
        Intent where = new Intent(Intent.ACTION_CREATE_DOCUMENT).addCategory(Intent.CATEGORY_OPENABLE).setType(save[1]).putExtra(Intent.EXTRA_TITLE, save[0]);
        if (!ask(where, SAVE)) note.setText("This phone has no app for saving files.");
    }

    /** False if the answer was for something else. */
    boolean answered(int what, int result, Intent data) {
        if (what != CAMERA && what != UPLOAD && what != SAVE) return false;
        boolean yes = result == Activity.RESULT_OK;
        Uri uri = data == null ? null : data.getData();
        if (what == CAMERA) {
            File page = Photos.file(home);
            if (yes && page.length() > 0) new Thread(() -> Native.document(page.getPath(), "", true)).start();
            else tell("nothing", "");
        } else if (what == UPLOAD) {
            if (yes && uri != null) new Thread(() -> fetch(uri)).start();
            else tell("nothing", "");
        } else if (yes && uri != null) {
            new Thread(() -> {
                String said = keep(uri);
                main.post(() -> { if (note != null) note.setText(said); });
            }).start();
        }
        return true;
    }

    private String nameOf(Uri uri) {
        try (Cursor c = home.getContentResolver().query(uri, new String[] {OpenableColumns.DISPLAY_NAME}, null, null, null)) {
            if (c != null && c.moveToFirst() && !TextUtils.isEmpty(c.getString(0))) return c.getString(0);
        } catch (RuntimeException e) {
            // Some apps do not say.
        }
        return "Document";
    }

    /** Copies what the user chose into this app, from where Rust takes it. */
    private void fetch(Uri uri) {
        File copy = new File(home.getCacheDir(), "chosen");
        try {
            String type = home.getContentResolver().getType(uri);
            boolean usual = type == null || !type.startsWith("image/") || type.equals("image/jpeg") || type.equals("image/png") || type.contains("tif");
            try (OutputStream out = new FileOutputStream(copy)) {
                if (usual) {
                    try (InputStream in = home.getContentResolver().openInputStream(uri)) {
                        if (in == null) throw new IOException();
                        byte[] some = new byte[1 << 16];
                        long all = 0;
                        for (int n; (n = in.read(some)) > 0; ) {
                            all += n;
                            if (all > MOST + 1024) break;
                            out.write(some, 0, n);
                        }
                    }
                } else {
                    // Phones also take pictures in forms that only Android can read, such as HEIC.
                    Bitmap picture = ImageDecoder.decodeBitmap(ImageDecoder.createSource(home.getContentResolver(), uri),
                            (decoder, info, source) -> decoder.setAllocator(ImageDecoder.ALLOCATOR_SOFTWARE));
                    picture.compress(Bitmap.CompressFormat.JPEG, 93, out);
                    picture.recycle();
                }
            }
        } catch (IOException | RuntimeException e) {
            copy.delete();
        }
        // Without a file Rust explains that it could not be opened.
        Native.document(copy.getPath(), nameOf(uri), false);
    }

    private String keep(Uri uri) {
        byte[] file = Native.documentFile();
        if (file == null) return "There is nothing to save any more.";
        try (OutputStream out = home.getContentResolver().openOutputStream(uri, "wt")) {
            if (out == null) throw new IOException();
            out.write(file);
            return "Saved.";
        } catch (IOException | RuntimeException e) {
            return "It could not be saved there.";
        }
    }

    /** Scrolls once it is higher than this. */
    private static final class Limited extends ScrollView {
        private final int most;

        Limited(Context context, int most) {
            super(context);
            this.most = most;
        }

        @Override protected void onMeasure(int width, int height) {
            super.onMeasure(width, MeasureSpec.makeMeasureSpec(most, MeasureSpec.AT_MOST));
        }
    }
}
