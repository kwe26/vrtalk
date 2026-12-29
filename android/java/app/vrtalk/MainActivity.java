package app.vrtalk;

import android.Manifest;
import android.app.Activity;
import android.app.AlertDialog;
import android.content.Context;
import android.content.pm.PackageManager;
import android.content.res.ColorStateList;
import android.graphics.Color;
import android.graphics.drawable.GradientDrawable;
import android.graphics.drawable.RippleDrawable;
import android.media.RingtoneManager;
import android.media.Ringtone;
import android.opengl.GLSurfaceView;
import android.os.Build;
import android.os.Bundle;
import android.os.Handler;
import android.os.Looper;
import android.os.SystemClock;
import android.text.InputType;
import android.view.Gravity;
import android.view.View;
import android.view.ViewGroup;
import android.view.WindowInsets;
import android.view.WindowManager;
import android.view.inputmethod.EditorInfo;
import android.view.inputmethod.InputMethodManager;
import android.widget.Button;
import android.widget.EditText;
import android.widget.FrameLayout;
import android.widget.ImageButton;
import android.widget.ImageView;
import android.widget.LinearLayout;
import android.widget.RadioButton;
import android.widget.RadioGroup;
import android.widget.ScrollView;
import android.widget.Switch;
import android.widget.TextView;
import javax.microedition.khronos.egl.EGLConfig;
import javax.microedition.khronos.opengles.GL10;
import org.json.JSONArray;
import org.json.JSONException;
import org.json.JSONObject;

/** The whole app: Ume fills the screen, with the chat and the message bar over her. */
public final class MainActivity extends Activity {
    static final int ACCENT = 0xFF6C5CE7, INK = 0xFF202128, MUTED = 0xFF7A7C8A, SOFT = 0xFFF3F3F7, DANGER = 0xFFD64045;
    private static final int ASK_MIC = 1, ASK_ALARMS = 2;
    static final String[][] LANGUAGES = {
        {"en-IN", "English"}, {"hi-IN", "हिन्दी"}, {"bn-IN", "বাংলা"}, {"gu-IN", "ગુજરાતી"}, {"kn-IN", "ಕನ್ನಡ"}, {"ml-IN", "മലയാളം"},
        {"mr-IN", "मराठी"}, {"od-IN", "ଓଡ଼ିଆ"}, {"pa-IN", "ਪੰਜਾਬੀ"}, {"ta-IN", "தமிழ்"}, {"te-IN", "తెలుగు"},
    };
    private static final long BUBBLE_MS = 25_000;
    private static final int BUBBLES = 4;
    /** Drawing more than this many pixels across costs battery and shows little. */
    private static final int MAX_WIDTH = 900;

    /** Whether the app is being looked at. */
    static volatile boolean onScreen;

    private final Handler clock = new Handler(Looper.getMainLooper());
    private final Sound sound = new Sound();
    private KeyStorage keys;
    private Ume ume;
    private LinearLayout chat, bar;
    private TextView status;
    private EditText words;
    private ImageButton mic, send;
    private ScrollView setup;
    private EditText keyField, nameField;
    private RadioGroup languages;
    private TextView setupError;
    /** Everything about the settings, made afresh each time they are opened. */
    private ScrollView settings;
    private static final int ASK_LIVE = 73;
    private boolean askedLive;
    private LinearLayout chess, question;
    private Papers papers;
    /** She may have the screen as soon as her service is on, if that is soon. */
    private long waitingSince = -1;
    private String chessShown = "";
    private boolean connected, busy, playing;
    private volatile int state = 0;
    private String problem = "";
    private Ringtone ring;

    /** Her picture, drawn on its own thread. */
    private final class Ume extends GLSurfaceView implements GLSurfaceView.Renderer {
        private int width, height;

        Ume(Context context) {
            super(context);
            setEGLContextClientVersion(3);
            setEGLConfigChooser(new SmoothEdges());
            setPreserveEGLContextOnPause(true);
            setRenderer(this);
        }

        @Override protected void onSizeChanged(int w, int h, int oldW, int oldH) {
            super.onSizeChanged(w, h, oldW, oldH);
            if (w > MAX_WIDTH) getHolder().setFixedSize(MAX_WIDTH, Math.round(h * (float) MAX_WIDTH / w));
        }

        @Override public void onSurfaceCreated(GL10 gl, EGLConfig config) { Native.surface(); }

        @Override public void onSurfaceChanged(GL10 gl, int w, int h) { width = w; height = h; }

        @Override public void onDrawFrame(GL10 gl) {
            state = Native.draw(width, height);
        }

        private float lastX, lastY, lastSpan, startX, startY;
        /** The fingers have moved or were several, so this is no tap. */
        private boolean moving, several;
        private long tapped;

        /** Two fingers zoom in on her, one moves the larger picture, two taps show all of it again. */
        @Override public boolean onTouchEvent(android.view.MotionEvent e) {
            int what = e.getActionMasked();
            int lifted = what == android.view.MotionEvent.ACTION_POINTER_UP ? e.getActionIndex() : -1;
            float x = 0, y = 0, span = 0;
            int fingers = 0;
            for (int i = 0; i < e.getPointerCount(); i++) {
                if (i == lifted) continue;
                x += e.getX(i);
                y += e.getY(i);
                fingers++;
            }
            x /= fingers;
            y /= fingers;
            for (int i = 0; i < e.getPointerCount(); i++) {
                if (i != lifted) span += Math.hypot(e.getX(i) - x, e.getY(i) - y) / fingers;
            }
            float w = getWidth(), h = getHeight();
            switch (what) {
                case android.view.MotionEvent.ACTION_DOWN:
                    hideKeyboard();
                    moving = several = false;
                    startX = x;
                    startY = y;
                    break;
                case android.view.MotionEvent.ACTION_POINTER_DOWN:
                    moving = several = true;
                    break;
                case android.view.MotionEvent.ACTION_MOVE:
                    if (!moving && Math.hypot(x - startX, y - startY) < dp(10)) return true;
                    if (moving) {
                        float factor = fingers > 1 && lastSpan > dp(8) && span > dp(8) ? span / lastSpan : 1;
                        // Around where the fingers were, then along with them.
                        Native.pinch(factor, lastX / w, lastY / h, (x - lastX) / w, (y - lastY) / h, w / h);
                    }
                    moving = true;
                    break;
                case android.view.MotionEvent.ACTION_UP:
                    if (several) break;
                    // A stroke counts for where it began.
                    float atX = startX / w, atY = startY / h;
                    boolean stroked = moving;
                    queueEvent(() -> Native.touch(atX, atY, stroked));
                    if (moving || playing) {
                        tapped = 0;
                    } else if (e.getEventTime() - tapped < 300) {
                        Native.pinch(0, 0, 0, 0, 0, 1);
                        tapped = 0;
                    } else {
                        tapped = e.getEventTime();
                    }
                    break;
                default:
                    break;
            }
            lastX = x;
            lastY = y;
            lastSpan = span;
            return true;
        }
    }

    // ---- Life of the app

    @Override protected void onCreate(Bundle state) {
        super.onCreate(state);
        keys = new KeyStorage(this);
        String about = Native.start(getFilesDir().getAbsolutePath());
        getWindow().addFlags(WindowManager.LayoutParams.FLAG_KEEP_SCREEN_ON);
        if (Build.VERSION.SDK_INT >= 30) getWindow().setDecorFitsSystemWindows(false);

        FrameLayout root = new FrameLayout(this);
        ume = new Ume(this);
        root.addView(ume, fill());
        root.addView(talk(), new FrameLayout.LayoutParams(-1, -2, Gravity.BOTTOM));
        ImageButton gear = round(R.drawable.settings, Color.WHITE, INK, "Settings");
        gear.setOnClickListener(v -> openSettings());
        FrameLayout corner = new FrameLayout(this);
        corner.addView(gear, new FrameLayout.LayoutParams(dp(44), dp(44)));
        FrameLayout.LayoutParams at = new FrameLayout.LayoutParams(-2, -2, Gravity.TOP | Gravity.END);
        at.setMargins(0, dp(12), dp(12), 0);
        root.addView(corner, at);
        chess = new LinearLayout(this);
        chess.setGravity(Gravity.CENTER_VERTICAL);
        chess.setBackground(shape(0xF7FFFFFF, 22));
        chess.setPadding(dp(14), dp(4), dp(6), dp(4));
        chess.setMinimumHeight(dp(44));
        chess.setVisibility(View.GONE);
        FrameLayout table = new FrameLayout(this);
        table.addView(chess, new FrameLayout.LayoutParams(-2, -2));
        FrameLayout.LayoutParams left = new FrameLayout.LayoutParams(-2, -2, Gravity.TOP | Gravity.START);
        left.setMargins(dp(12), dp(12), dp(64), 0);
        root.addView(table, left);
        settings = new ScrollView(this);
        settings.setBackgroundColor(Color.WHITE);
        settings.setClickable(true);
        settings.setVisibility(View.GONE);
        root.addView(settings, fill());
        setup = setup(about);
        root.addView(setup, fill());
        setContentView(root);
        root.setOnApplyWindowInsetsListener((v, insets) -> {
            int top, bottom;
            if (Build.VERSION.SDK_INT >= 30) {
                android.graphics.Insets bars = insets.getInsets(WindowInsets.Type.systemBars() | WindowInsets.Type.displayCutout());
                top = bars.top;
                bottom = Math.max(bars.bottom, insets.getInsets(WindowInsets.Type.ime()).bottom);
            } else {
                top = insets.getSystemWindowInsetTop();
                bottom = insets.getSystemWindowInsetBottom();
            }
            // She stays where she is; only the controls make room for the keyboard.
            bar.setPadding(dp(12), 0, dp(12), bottom + dp(12));
            corner.setPadding(0, top, 0, 0);
            table.setPadding(0, top, 0, 0);
            settings.setPadding(0, top, 0, bottom);
            setup.setPadding(0, top, 0, bottom);
            return insets;
        });

        String key = keys.load();
        if (key == null) openSetup(""); else connect(key);
    }

    @Override protected void onResume() {
        super.onResume();
        onScreen = true;
        if (waitingSince >= 0 && UmeScreen.ready()) {
            boolean soon = SystemClock.uptimeMillis() - waitingSince < 180_000;
            waitingSince = -1;
            if (soon) giveScreen();
        }
        ume.onResume();
        clock.post(tick);
    }

    @Override protected void onPause() {
        onScreen = false;
        clock.removeCallbacks(tick);
        sound.hush();
        // Nothing is recorded or sent while the app is out of sight.
        sound.stop();
        if (ring != null) ring.stop();
        showMic();
        ume.onPause();
        super.onPause();
    }

    @Override public void onBackPressed() {
        if (setup.getVisibility() == View.VISIBLE && connected) closeSetup();
        else if (setup.getVisibility() != View.VISIBLE && settings.getVisibility() == View.VISIBLE) closeSettings();
        else super.onBackPressed();
    }

    private void connect(String key) {
        problem = Native.connect(key);
        connected = problem.isEmpty();
        showStatus();
    }

    private final Runnable tick = new Runnable() {
        @Override public void run() {
            if (sound.recording() && sound.full()) toggleMic();
            try {
                JSONArray news = new JSONArray(Native.poll(sound.head(), sound.recording(), words.length() > 0));
                for (int i = 0; i < news.length(); i++) handle(news.getJSONObject(i));
            } catch (JSONException e) {
                problem = "Something went wrong. Please try again.";
            }
            fade();
            showStatus();
            clock.postDelayed(this, 40);
        }
    };

    private void handle(JSONObject news) throws JSONException {
        if (news.has("me")) bubble(news.getString("me"), true);
        if (news.has("ume")) bubble(news.getString("ume"), false);
        if (news.has("card")) papers.show(news.optJSONObject("card"));
        if (news.has("open")) papers.open(news.getString("open"));
        if (news.has("hush")) sound.hush();
        if (news.has("felt")) ume.performHapticFeedback(android.view.HapticFeedbackConstants.VIRTUAL_KEY);
        if (news.optString("screen").equals("give")) giveScreen();
        if (news.optString("screen").equals("away")) moveTaskToBack(true);
        if (news.has("voice")) sound.play(Native.sound(), news.getInt("voice"), (float) news.optDouble("volume", 1));
        if (news.has("alarm")) {
            bubble(news.getString("alarm"), false);
            if (news.optBoolean("ring")) ring = RingtoneManager.getRingtone(this, RingtoneManager.getDefaultUri(RingtoneManager.TYPE_NOTIFICATION));
            if (news.optBoolean("ring") && ring != null) ring.play();
        }
        if (news.has("alarms")) keepAlarms(news.getJSONArray("alarms"));
        if (news.has("busy")) {
            busy = news.getBoolean("busy");
            showChess(news.optJSONObject("chess"));
            question.setVisibility(news.optBoolean("asking") ? View.VISIBLE : View.GONE);
        }
        if (news.has("error")) {
            problem = news.getString("error");
            if (news.optBoolean("key")) {
                keys.delete();
                connected = false;
                openSetup("Sarvam did not accept that key. Please check it.");
            }
        }
    }

    // ---- Chat

    private View talk() {
        LinearLayout all = column();
        chat = column();
        chat.setPadding(dp(16), 0, dp(16), dp(8));
        all.addView(chat);
        question = new LinearLayout(this);
        question.setGravity(Gravity.CENTER);
        question.addView(chip("Yes, use my screen", true, () -> Native.choose("screen", "true")));
        question.addView(chip("No", false, () -> Native.choose("screen", "false")), beside());
        question.setPadding(0, 0, 0, dp(8));
        question.setVisibility(View.GONE);
        all.addView(question);
        papers = new Papers(this);
        LinearLayout.LayoutParams wide = new LinearLayout.LayoutParams(-1, -2);
        wide.setMargins(dp(12), 0, dp(12), dp(8));
        all.addView(papers, wide);
        status = text("", 13, MUTED);
        status.setBackground(shape(0xF2FFFFFF, 12));
        status.setPadding(dp(12), dp(6), dp(12), dp(6));
        LinearLayout.LayoutParams at = new LinearLayout.LayoutParams(-2, -2);
        at.setMargins(dp(16), 0, dp(16), dp(8));
        at.gravity = Gravity.CENTER_HORIZONTAL;
        all.addView(status, at);

        bar = column();
        LinearLayout field = new LinearLayout(this);
        field.setGravity(Gravity.CENTER_VERTICAL);
        field.setBackground(shape(Color.WHITE, 28));
        field.setElevation(dp(6));
        field.setPadding(dp(6), dp(6), dp(6), dp(6));
        mic = round(R.drawable.mic, SOFT, INK, "Speak");
        mic.setOnClickListener(v -> toggleMic());
        field.addView(mic, new LinearLayout.LayoutParams(dp(44), dp(44)));
        words = new EditText(this);
        words.setHint("Message Ume");
        words.setTextColor(INK);
        words.setHintTextColor(MUTED);
        words.setTextSize(16);
        words.setBackground(null);
        words.setMaxLines(4);
        words.setPadding(dp(12), dp(8), dp(8), dp(8));
        words.setInputType(InputType.TYPE_CLASS_TEXT | InputType.TYPE_TEXT_FLAG_CAP_SENTENCES);
        words.setImeOptions(EditorInfo.IME_ACTION_SEND | EditorInfo.IME_FLAG_NO_EXTRACT_UI);
        words.setOnEditorActionListener((v, action, event) -> {
            if (action != EditorInfo.IME_ACTION_SEND && event == null) return false;
            if (event == null || event.getAction() == android.view.KeyEvent.ACTION_DOWN) sendWords();
            return true;
        });
        field.addView(words, new LinearLayout.LayoutParams(0, -2, 1));
        send = round(R.drawable.send, ACCENT, Color.WHITE, "Send");
        send.setOnClickListener(v -> sendWords());
        field.addView(send, new LinearLayout.LayoutParams(dp(44), dp(44)));
        bar.addView(field, new LinearLayout.LayoutParams(-1, -2));
        all.addView(bar);
        return all;
    }

    private void sendWords() {
        String said = words.getText().toString().trim();
        if (said.isEmpty() || busy) return;
        if (!connected) {
            openSetup("");
            return;
        }
        problem = "";
        words.setText("");
        Native.say(said);
    }

    private void toggleMic() {
        if (sound.recording()) {
            Native.hear(sound.stop());
        } else if (!connected) {
            openSetup("");
        } else if (busy) {
            return;
        } else if (checkSelfPermission(Manifest.permission.RECORD_AUDIO) != PackageManager.PERMISSION_GRANTED) {
            requestPermissions(new String[] {Manifest.permission.RECORD_AUDIO}, ASK_MIC);
        } else {
            sound.hush();
            problem = sound.listen() ? "" : "The microphone could not be opened. Is another app using it?";
        }
        showMic();
    }

    @Override public void onRequestPermissionsResult(int request, String[] names, int[] results) {
        if (request == ASK_ALARMS && (results.length == 0 || results[0] != PackageManager.PERMISSION_GRANTED)) {
            problem = "Without notifications, alarms ring only while the app is open.";
        }
        if (request == ASK_LIVE) giveScreen();
        if (request != ASK_MIC) return;
        if (results.length > 0 && results[0] == PackageManager.PERMISSION_GRANTED) toggleMic();
        else problem = "To speak to Ume, allow the microphone in Android's settings for VRTalk.";
    }

    @Override protected void onActivityResult(int request, int result, android.content.Intent data) {
        if (!papers.answered(request, result, data)) super.onActivityResult(request, result, data);
    }

    void trouble(String what) {
        problem = what;
        showStatus();
    }

    private void showMic() {
        boolean on = sound.recording();
        mic.setImageResource(on ? R.drawable.stop : R.drawable.mic);
        mic.setImageTintList(ColorStateList.valueOf(on ? Color.WHITE : INK));
        mic.setBackground(pressed(on ? DANGER : SOFT, 22));
        mic.setContentDescription(on ? "Stop and send" : "Speak");
    }

    private void bubble(String said, boolean mine) {
        TextView t = text(said, 16, mine ? Color.WHITE : INK);
        t.setBackground(shape(mine ? ACCENT : 0xF7FFFFFF, 18));
        t.setPadding(dp(14), dp(10), dp(14), dp(10));
        t.setMaxWidth(getResources().getDisplayMetrics().widthPixels * 4 / 5);
        t.setTag(SystemClock.uptimeMillis());
        LinearLayout.LayoutParams at = new LinearLayout.LayoutParams(-2, -2);
        at.gravity = mine ? Gravity.END : Gravity.START;
        at.topMargin = dp(6);
        chat.addView(t, at);
        while (chat.getChildCount() > BUBBLES) chat.removeViewAt(0);
    }

    /** Old bubbles go away, so that she is not hidden. */
    private void fade() {
        for (int i = chat.getChildCount() - 1; i >= 0; i--) {
            View v = chat.getChildAt(i);
            float left = (BUBBLE_MS - (SystemClock.uptimeMillis() - (Long) v.getTag())) / 1500f;
            if (left <= 0) chat.removeViewAt(i); else v.setAlpha(Math.min(1, left));
        }
    }

    private void showStatus() {
        String now = !problem.isEmpty() ? problem
                : state == 0 ? "Ume is getting ready…"
                : state == 2 ? "Ume is changing clothes…"
                : UmeScreen.atWork() && !sound.recording() ? "Ume has your screen. Write or speak to tell her more."
                : sound.recording() ? "Listening. Tap again to send."
                : busy ? "Ume is thinking…" : "";
        if (!now.contentEquals(status.getText())) status.setText(now);
        status.setTextColor(problem.isEmpty() ? MUTED : DANGER);
        status.setVisibility(now.isEmpty() ? View.GONE : View.VISIBLE);
        send.setAlpha(busy ? 0.4f : 1);
    }

    // ---- Setup and settings

    private ScrollView setup(String about) {
        String name = "", language = "en-IN";
        try {
            JSONObject saved = new JSONObject(about);
            name = saved.optString("name");
            language = saved.optString("language", language);
        } catch (JSONException e) {
            // First start.
        }
        ScrollView scroll = new ScrollView(this);
        scroll.setBackgroundColor(Color.WHITE);
        scroll.setFillViewport(true);
        scroll.setClickable(true);
        LinearLayout page = column();
        page.setPadding(dp(24), dp(16), dp(24), dp(24));
        ImageView picture = new ImageView(this);
        picture.setImageResource(R.drawable.welcome);
        picture.setAdjustViewBounds(true);
        LinearLayout.LayoutParams at = new LinearLayout.LayoutParams(-1, dp(220));
        page.addView(picture, at);
        page.addView(text("Talk with Ume", 26, INK));
        page.addView(text("Test version for Android. She needs your own Sarvam API key.", 14, MUTED));
        page.addView(label("Sarvam API key"));
        keyField = field("Paste your key", InputType.TYPE_CLASS_TEXT | InputType.TYPE_TEXT_VARIATION_PASSWORD);
        page.addView(keyField, new LinearLayout.LayoutParams(-1, -2));
        page.addView(label("What should Ume call you?"));
        nameField = field("Your name or nickname (optional)", InputType.TYPE_CLASS_TEXT | InputType.TYPE_TEXT_FLAG_CAP_WORDS);
        nameField.setText(name);
        page.addView(nameField, new LinearLayout.LayoutParams(-1, -2));
        page.addView(label("Which language do you mainly speak?"));
        languages = new RadioGroup(this);
        for (String[] one : LANGUAGES) {
            RadioButton b = new RadioButton(this);
            b.setId(View.generateViewId());
            b.setText(one[1]);
            b.setTextColor(INK);
            b.setTextSize(16);
            b.setMinHeight(dp(48));
            b.setTag(one[0]);
            languages.addView(b);
            if (one[0].equals(language)) languages.check(b.getId());
        }
        page.addView(languages);
        setupError = text("", 14, DANGER);
        page.addView(setupError);
        Button done = button("Start talking", ACCENT, Color.WHITE);
        done.setOnClickListener(v -> finishSetup());
        page.addView(done, wide());
        scroll.addView(page);
        scroll.setVisibility(View.GONE);
        return scroll;
    }

    private void openSetup(String error) {
        setupError.setText(error);
        keyField.setText("");
        keyField.setHint(connected ? "Saved. Paste another to change it" : "Paste your key");
        setup.setVisibility(View.VISIBLE);
        setup.scrollTo(0, 0);
    }

    private void closeSetup() {
        setup.setVisibility(View.GONE);
        hideKeyboard();
    }

    void hideKeyboard() {
        ((InputMethodManager) getSystemService(INPUT_METHOD_SERVICE)).hideSoftInputFromWindow(setup.getWindowToken(), 0);
        words.clearFocus();
    }

    // ---- Her turn at the screen

    /** The user has said yes. */
    private void giveScreen() {
        if (Build.VERSION.SDK_INT < 30) {
            problem = "Using the screen needs Android 11 or newer.";
        } else if (UmeScreen.ready()) {
            if (!askedLive && checkSelfPermission(Manifest.permission.RECORD_AUDIO) != PackageManager.PERMISSION_GRANTED) {
                // For live voice; she can work without it.
                askedLive = true;
                requestPermissions(new String[] {Manifest.permission.RECORD_AUDIO}, ASK_LIVE);
                return;
            }
            if (UmeScreen.begin()) moveTaskToBack(true);
            else problem = "Ume could not take the screen. Please try again.";
        } else {
            new AlertDialog.Builder(this)
                    .setTitle("Let Ume help on your screen")
                    .setMessage("Android asks you to turn this on once.\n\n"
                            + "1. In the next screen open Installed apps (or Downloaded apps).\n"
                            + "2. Choose \"Ume: help on the screen\" and turn it on.\n"
                            + "3. Come back here.\n\n"
                            + "If it is greyed out: open Android's App info for VRTalk, tap the three dots, then Allow restricted settings.\n\n"
                            + "While she helps, pictures of your screen and what you say go to Sarvam. Close anything private first. "
                            + "Stop is always at the top.")
                    .setPositiveButton("Open settings", (d, w) -> {
                        waitingSince = SystemClock.uptimeMillis();
                        startActivity(new android.content.Intent(android.provider.Settings.ACTION_ACCESSIBILITY_SETTINGS));
                    })
                    .setNegativeButton("Not now", null).show();
        }
    }

    // ---- Chess

    private void showChess(JSONObject game) {
        String now = game == null ? "" : game.toString();
        if (now.equals(chessShown)) return;
        chessShown = now;
        playing = game != null;
        chess.removeAllViews();
        chess.setVisibility(playing ? View.VISIBLE : View.GONE);
        if (!playing) return;
        chess.addView(text(game.optString("status"), 15, INK));
        if (game.optBoolean("waiting")) chess.addView(chip("Ask her to move", true, () -> Native.choose("ask-move", "")), beside());
        if (game.optBoolean("over")) chess.addView(chip("New game", true, () -> Native.choose("chess", "true")), beside());
        chess.addView(chip("End", false, () -> Native.choose("chess", "false")), beside());
    }

    // ---- Settings

    /** Alarms also ring while the app is closed, if notifications are allowed. */
    private void keepAlarms(JSONArray alarms) {
        Alarms.keep(this, alarms);
        if (alarms.length() > 0 && Build.VERSION.SDK_INT >= 33
                && checkSelfPermission(Manifest.permission.POST_NOTIFICATIONS) != PackageManager.PERMISSION_GRANTED) {
            requestPermissions(new String[] {Manifest.permission.POST_NOTIFICATIONS}, ASK_ALARMS);
        }
    }

    private void openSettings() {
        hideKeyboard();
        showSettings();
        settings.setVisibility(View.VISIBLE);
        settings.scrollTo(0, 0);
    }

    private void closeSettings() {
        View name = settings.findViewWithTag("name");
        if (name != null) Native.choose("name", ((EditText) name).getText().toString());
        settings.setVisibility(View.GONE);
        hideKeyboard();
    }

    private void choose(String what, String value) {
        Native.choose(what, value);
        showSettings();
    }

    private void showSettings() {
        JSONObject now;
        try {
            now = new JSONObject(Native.about());
        } catch (JSONException e) {
            return;
        }
        // What is being typed stays.
        View typed = settings.findViewWithTag("name");
        String name = typed != null && settings.getVisibility() == View.VISIBLE
                ? ((EditText) typed).getText().toString() : now.optString("name");
        LinearLayout page = column();
        page.setPadding(dp(24), dp(12), dp(24), dp(32));
        LinearLayout top = new LinearLayout(this);
        top.setGravity(Gravity.CENTER_VERTICAL);
        top.addView(text("Settings", 26, INK), new LinearLayout.LayoutParams(0, -2, 1));
        ImageButton close = round(R.drawable.close, SOFT, INK, "Close settings");
        close.setOnClickListener(v -> closeSettings());
        top.addView(close, new LinearLayout.LayoutParams(dp(44), dp(44)));
        page.addView(top);

        page.addView(label("Outfit"));
        Rows outfits = new Rows(this, dp(8));
        JSONArray all = now.optJSONArray("outfits");
        for (int i = 0; all != null && i < all.length(); i++) {
            String tag = all.optJSONArray(i).optString(0);
            outfits.addView(chip(all.optJSONArray(i).optString(1), tag.equals(now.optString("outfit")), () -> choose("outfit", tag)));
        }
        page.addView(outfits);

        page.addView(label("Light"));
        page.addView(toggle("Lamp in her room", "lamp", now));
        page.addView(toggle("Curtains open", "curtains", now));
        page.addView(toggle("Soft glow", "glow", now));
        page.addView(text("Turn the glow off if the picture is hazy or the phone gets warm.", 13, MUTED));

        page.addView(label("Chess"));
        boolean board = now.optBoolean("chess");
        Rows game = new Rows(this, dp(8));
        game.addView(chip(board ? "Put the board away" : "Play chess", board, () -> {
            Native.choose("chess", board ? "false" : "true");
            closeSettings();
        }));
        page.addView(game);

        page.addView(label("Talking"));
        page.addView(toggle("Speak replies", "speak", now));
        page.addView(toggle("Let her start chats", "initiate", now));
        page.addView(label("Help on your screen"));
        page.addView(toggle("Ask before every step", "careful", now));
        page.addView(text("Ume always asks before risky steps such as sending, calling, paying or deleting.", 13, MUTED));
        page.addView(label("Language"));
        Rows tongues = new Rows(this, dp(8));
        for (String[] one : LANGUAGES) {
            tongues.addView(chip(one[1], one[0].equals(now.optString("language")), () -> choose("language", one[0])));
        }
        page.addView(tongues);
        page.addView(label("Your name"));
        EditText field = field("What Ume calls you", InputType.TYPE_CLASS_TEXT | InputType.TYPE_TEXT_FLAG_CAP_WORDS);
        field.setText(name);
        field.setTag("name");
        page.addView(field, new LinearLayout.LayoutParams(-1, -2));

        list(page, "Alarms", now.optJSONArray("alarms"), "delete-alarm");
        list(page, "Notes", now.optJSONArray("notes"), "delete-note");
        list(page, "What she remembers about you", now.optJSONArray("facts"), "delete-fact");

        Button key = button("Change the Sarvam key", SOFT, INK);
        key.setOnClickListener(v -> {
            closeSettings();
            openSetup("");
        });
        LinearLayout.LayoutParams at = wide();
        at.topMargin = dp(28);
        page.addView(key, at);
        Button forget = button("Forget our conversations", SOFT, DANGER);
        forget.setOnClickListener(v -> new AlertDialog.Builder(this)
                .setMessage("Ume will forget your conversations and what she learned about you. Your name, notes and alarms stay.")
                .setPositiveButton("Forget", (d, w) -> {
                    Native.forget();
                    chat.removeAllViews();
                    closeSettings();
                })
                .setNegativeButton("Cancel", null).show());
        page.addView(forget, wide());

        int where = settings.getScrollY();
        settings.removeAllViews();
        settings.addView(page);
        settings.post(() -> settings.scrollTo(0, where));
    }

    private void list(LinearLayout page, String title, JSONArray items, String delete) {
        if (items == null || items.length() == 0) return;
        page.addView(label(title));
        for (int i = 0; i < items.length(); i++) {
            String item = items.optString(i);
            LinearLayout row = new LinearLayout(this);
            row.setGravity(Gravity.CENTER_VERTICAL);
            row.addView(text(item, 15, INK), new LinearLayout.LayoutParams(0, -2, 1));
            ImageButton gone = round(R.drawable.close, Color.WHITE, MUTED, "Delete " + item);
            gone.setOnClickListener(v -> choose(delete, item));
            row.addView(gone, new LinearLayout.LayoutParams(dp(44), dp(44)));
            page.addView(row);
        }
    }

    private Switch toggle(String about, String what, JSONObject now) {
        Switch s = new Switch(this);
        s.setText(about);
        s.setTextSize(16);
        s.setTextColor(INK);
        s.setMinHeight(dp(48));
        s.setChecked(now.optBoolean(what));
        s.setOnCheckedChangeListener((v, on) -> Native.choose(what, String.valueOf(on)));
        return s;
    }

    Button chip(String s, boolean chosen, Runnable run) {
        Button b = button(s, chosen ? ACCENT : SOFT, chosen ? Color.WHITE : INK);
        b.setBackground(pressed(chosen ? ACCENT : SOFT, 20));
        b.setTextSize(15);
        b.setMinWidth(0);
        b.setMinimumWidth(0);
        b.setMinHeight(dp(40));
        b.setMinimumHeight(dp(40));
        b.setPadding(dp(16), 0, dp(16), 0);
        b.setOnClickListener(v -> run.run());
        return b;
    }

    private LinearLayout.LayoutParams beside() {
        LinearLayout.LayoutParams at = new LinearLayout.LayoutParams(-2, dp(40));
        at.leftMargin = dp(8);
        return at;
    }

    private void finishSetup() {
        String key = keyField.getText().toString().trim();
        if (key.isEmpty() && !connected) {
            setupError.setText("Please paste your Sarvam API key.");
            return;
        }
        View chosen = languages.findViewById(languages.getCheckedRadioButtonId());
        Native.configure(nameField.getText().toString(), chosen == null ? "en-IN" : (String) chosen.getTag());
        problem = "";
        if (!key.isEmpty()) {
            boolean kept = keys.save(key);
            connect(key);
            if (connected && !kept) problem = "The key could not be saved, so you will be asked again next time.";
        }
        closeSetup();
    }

    // ---- Pieces

    int dp(float n) { return Math.round(n * getResources().getDisplayMetrics().density); }

    private static FrameLayout.LayoutParams fill() { return new FrameLayout.LayoutParams(-1, -1); }

    private LinearLayout.LayoutParams wide() {
        LinearLayout.LayoutParams at = new LinearLayout.LayoutParams(-1, dp(52));
        at.topMargin = dp(12);
        return at;
    }

    private LinearLayout column() {
        LinearLayout l = new LinearLayout(this);
        l.setOrientation(LinearLayout.VERTICAL);
        return l;
    }

    TextView text(String s, float size, int color) {
        TextView t = new TextView(this);
        t.setText(s);
        t.setTextSize(size);
        t.setTextColor(color);
        return t;
    }

    private TextView label(String s) {
        TextView t = text(s, 15, INK);
        t.setPadding(0, dp(18), 0, dp(6));
        return t;
    }

    EditText field(String hint, int type) {
        EditText e = new EditText(this);
        e.setHint(hint);
        e.setInputType(type);
        e.setTextColor(INK);
        e.setHintTextColor(MUTED);
        e.setTextSize(16);
        e.setSingleLine(true);
        // Single line resets how a password is shown.
        e.setInputType(type);
        e.setBackground(shape(SOFT, 12));
        e.setPadding(dp(14), dp(12), dp(14), dp(12));
        // Keyboards must not learn the key.
        e.setImeOptions(EditorInfo.IME_ACTION_NEXT | EditorInfo.IME_FLAG_NO_PERSONALIZED_LEARNING);
        return e;
    }

    private Button button(String s, int fill, int ink) {
        Button b = new Button(this);
        b.setText(s);
        b.setAllCaps(false);
        b.setTextSize(16);
        b.setTextColor(ink);
        b.setBackground(pressed(fill, 14));
        b.setStateListAnimator(null);
        return b;
    }

    ImageButton round(int icon, int fill, int ink, String about) {
        ImageButton b = new ImageButton(this);
        b.setImageResource(icon);
        b.setImageTintList(ColorStateList.valueOf(ink));
        b.setBackground(pressed(fill, 22));
        b.setContentDescription(about);
        return b;
    }

    GradientDrawable shape(int color, float radius) {
        GradientDrawable d = new GradientDrawable();
        d.setColor(color);
        d.setCornerRadius(dp(radius));
        return d;
    }

    RippleDrawable pressed(int color, float radius) {
        return new RippleDrawable(ColorStateList.valueOf(0x30000000), shape(color, radius), null);
    }
}
