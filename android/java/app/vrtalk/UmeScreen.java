package app.vrtalk;

import android.accessibilityservice.AccessibilityService;
import android.accessibilityservice.GestureDescription;
import android.content.BroadcastReceiver;
import android.content.Context;
import android.content.Intent;
import android.content.IntentFilter;
import android.content.pm.PackageManager;
import android.content.pm.ResolveInfo;
import android.content.res.ColorStateList;
import android.graphics.Bitmap;
import android.graphics.Color;
import android.graphics.Path;
import android.graphics.PixelFormat;
import android.graphics.Point;
import android.graphics.Rect;
import android.graphics.drawable.GradientDrawable;
import android.media.AudioManager;
import android.net.Uri;
import android.os.Build;
import android.os.Bundle;
import android.os.Handler;
import android.os.Looper;
import android.os.SystemClock;
import android.util.Base64;
import android.view.Display;
import android.view.Gravity;
import android.view.View;
import android.view.WindowManager;
import android.view.accessibility.AccessibilityEvent;
import android.view.accessibility.AccessibilityNodeInfo;
import android.view.accessibility.AccessibilityWindowInfo;
import android.widget.Button;
import android.widget.LinearLayout;
import android.widget.TextView;
import java.io.ByteArrayOutputStream;
import java.util.List;
import java.util.Locale;
import java.util.concurrent.CountDownLatch;
import java.util.concurrent.TimeUnit;
import java.util.concurrent.atomic.AtomicReference;
import org.json.JSONArray;
import org.json.JSONException;
import org.json.JSONObject;

/**
 * Ume's eyes and hands on the phone's screen. The user turns it on in Android's accessibility settings, and it does
 * nothing until they say yes to her in the app. While she works, a bar with a Stop button is over everything.
 */
public final class UmeScreen extends AccessibilityService {
    private static final int INK = 0xFF202128, MUTED = 0xFF7A7C8A, SOFT = 0xFFF3F3F7, ACCENT = 0xFF6C5CE7, DANGER = 0xFFD64045;
    /** Enough for a busy screen without swamping the model. */
    private static final int MOST = 120;
    private static final int PICTURE_HEIGHT = 1280;

    private static volatile UmeScreen service;
    /** She may look and touch only while this is set. */
    private static volatile boolean working;

    private final Handler main = new Handler(Looper.getMainLooper());
    private final Sound sound = new Sound();
    private WindowManager windows;
    private LinearLayout bar, buttons;
    private WindowManager.LayoutParams place;
    private TextView status, message;
    private View ring;
    private String doing = "", said = "", question = "";
    private boolean asking;
    /** Live voice: the microphone is open whenever nothing is playing. */
    private static boolean live = true;
    /** Listen to the next sentence although something plays. */
    private boolean anyway;
    private long listeningSince, checked;
    private Button micButton;
    private String micSays = "";

    // ---- Beginning and end, on the main thread

    static boolean ready() {
        return service != null && Build.VERSION.SDK_INT >= 30;
    }

    static boolean atWork() {
        return working;
    }

    static boolean begin() {
        UmeScreen s = service;
        if (s == null || working) return false;
        working = true;
        if (!Native.screenStart(UmeScreen.class)) {
            working = false;
            return false;
        }
        s.show();
        s.main.post(s.tick);
        // From the app in front, so that the microphone may stay open behind others.
        if (s.micAllowed()) {
            try {
                s.startForegroundService(new Intent(s, Listening.class));
            } catch (RuntimeException e) {
                live = false;
            }
        }
        return true;
    }

    static void end() {
        if (!working) return;
        working = false;
        Native.screenStop();
        UmeScreen s = service;
        if (s != null) {
            s.hide();
            s.stopService(new Intent(s, Listening.class));
        }
    }

    @Override protected void onServiceConnected() {
        windows = getSystemService(WindowManager.class);
        service = this;
        registerReceiver(screenOff, new IntentFilter(Intent.ACTION_SCREEN_OFF));
    }

    /** Nobody can watch her with the screen off. */
    private final BroadcastReceiver screenOff = new BroadcastReceiver() {
        @Override public void onReceive(Context context, Intent intent) { end(); }
    };

    @Override public boolean onUnbind(Intent intent) {
        end();
        service = null;
        try {
            unregisterReceiver(screenOff);
        } catch (IllegalArgumentException e) {
            // It was never connected.
        }
        return super.onUnbind(intent);
    }

    @Override public void onAccessibilityEvent(AccessibilityEvent event) {}

    @Override public void onInterrupt() {}

    // ---- The bar

    private final Runnable tick = new Runnable() {
        @Override public void run() {
            if (!working) return;
            try {
                JSONArray news = new JSONArray(Native.screenPoll());
                for (int i = 0; i < news.length(); i++) hear(news.getJSONObject(i));
            } catch (JSONException e) {
                end();
                return;
            }
            listen();
            main.postDelayed(this, 100);
        }
    };

    private boolean micAllowed() {
        return checkSelfPermission(android.Manifest.permission.RECORD_AUDIO) == PackageManager.PERMISSION_GRANTED;
    }

    /** Live voice. While she or anything else is heard the microphone is closed: a video is not the user. */
    private void listen() {
        boolean speaking = sound.head() >= 0;
        boolean playing = !speaking && !anyway && getSystemService(AudioManager.class).isMusicActive();
        String says = !live || !micAllowed() ? "Mic off" : playing ? "Talk" : "Mic on";
        if (!says.equals(micSays)) {
            micSays = says;
            micButton.setText(says);
            micButton.setContentDescription(says.equals("Talk") ? "Talk although something is playing" : "Live voice: " + says);
        }
        long now = SystemClock.uptimeMillis();
        if (!says.equals("Mic on") || speaking || MainActivity.onScreen) {
            if (sound.recording()) sound.stop();
            return;
        }
        if (!sound.recording()) {
            if (sound.listen()) {
                listeningSince = now;
            } else {
                live = false;
                said = "The microphone could not be opened. Is another app using it?";
                refresh();
            }
            return;
        }
        if (now - checked < 200) return;
        checked = now;
        int state = Native.utterance(sound.soFar());
        if (state == 2 || state == 1 && sound.full()) {
            anyway = false;
            Native.screenHear(sound.stop());
        } else if (state == 0 && now - listeningSince > 8000) {
            // Start afresh, so that a long quiet does not fill the recording.
            anyway = false;
            sound.stop();
        }
    }

    private void micTapped() {
        if (micSays.equals("Talk")) {
            anyway = true;
        } else if (!micAllowed()) {
            said = "To speak to Ume, allow the microphone for VRTalk in Android's settings.";
            refresh();
        } else {
            live = !live;
        }
    }

    private void hear(JSONObject news) throws JSONException {
        if (news.has("voice")) {
            sound.play(Native.sound(), news.getInt("voice"), 1);
            return;
        }
        if (news.has("status")) doing = news.getString("status");
        if (news.has("did")) said = news.getString("did");
        if (news.has("says")) said = news.getString("says");
        if (news.has("error")) said = news.getString("error");
        if (news.has("heard")) said = "You: " + news.getString("heard");
        if (news.has("ask")) {
            asking = true;
            question = news.getString("ask");
            // Only what is said from now on can be the answer.
            if (sound.recording()) sound.stop();
        } else if (news.has("did") || news.has("says") || news.optString("status").startsWith("Looking")
                || news.has("status") && doing.isEmpty()) {
            asking = false;
            unpoint();
        }
        refresh();
    }

    private void show() {
        doing = "";
        said = "";
        asking = false;
        bar = new LinearLayout(this);
        bar.setOrientation(LinearLayout.VERTICAL);
        bar.setBackground(shape(Color.WHITE, 20));
        bar.setPadding(dp(14), dp(8), dp(8), dp(8));
        LinearLayout top = new LinearLayout(this);
        top.setGravity(Gravity.CENTER_VERTICAL);
        View dot = new View(this);
        dot.setBackground(shape(DANGER, 5));
        top.addView(dot, new LinearLayout.LayoutParams(dp(10), dp(10)));
        TextView title = text(14, INK);
        title.setText("Ume is using your screen");
        title.setPadding(dp(8), 0, dp(8), 0);
        top.addView(title, new LinearLayout.LayoutParams(0, -2, 1));
        micSays = "Mic on";
        micButton = button(micSays, SOFT, INK, this::micTapped);
        top.addView(micButton);
        top.addView(button("Stop", DANGER, Color.WHITE, UmeScreen::end), besideTop());
        bar.addView(top);
        message = text(14, INK);
        message.setMaxLines(8);
        message.setPadding(0, dp(4), dp(6), dp(2));
        bar.addView(message);
        status = text(12, MUTED);
        bar.addView(status);
        buttons = new LinearLayout(this);
        buttons.setGravity(Gravity.END);
        bar.addView(buttons, new LinearLayout.LayoutParams(-1, -2));
        place = layer(getResources().getDisplayMetrics().widthPixels - dp(24), -2, WindowManager.LayoutParams.FLAG_KEEP_SCREEN_ON);
        place.gravity = Gravity.TOP | Gravity.CENTER_HORIZONTAL;
        place.y = dp(4);
        windows.addView(bar, place);
        refresh();
    }

    private void hide() {
        main.removeCallbacks(tick);
        sound.hush();
        sound.stop();
        anyway = false;
        unpoint();
        if (bar != null) windows.removeView(bar);
        bar = null;
    }

    private void refresh() {
        if (bar == null) return;
        message.setText(asking ? "May I do this?\n" + question : said);
        message.setVisibility(said.isEmpty() && !asking ? View.GONE : View.VISIBLE);
        status.setText(doing);
        status.setVisibility(doing.isEmpty() || asking ? View.GONE : View.VISIBLE);
        buttons.removeAllViews();
        if (asking) {
            buttons.addView(button("Don't", SOFT, INK, () -> answer(false)), beside());
            buttons.addView(button("Allow", ACCENT, Color.WHITE, () -> answer(true)), beside());
        } else if (doing.isEmpty() && !said.isEmpty()) {
            // She has finished or wants to know something.
            buttons.addView(button("Tell her more", SOFT, INK, this::openApp), beside());
            buttons.addView(button("Done", ACCENT, Color.WHITE, () -> {
                end();
                openApp();
            }), beside());
        }
    }

    private void answer(boolean yes) {
        asking = false;
        said = "";
        unpoint();
        refresh();
        Native.screenAllow(yes);
    }

    private void openApp() {
        startActivity(new Intent(this, MainActivity.class).addFlags(Intent.FLAG_ACTIVITY_NEW_TASK));
    }

    private WindowManager.LayoutParams layer(int width, int height, int more) {
        return new WindowManager.LayoutParams(width, height, WindowManager.LayoutParams.TYPE_ACCESSIBILITY_OVERLAY,
                WindowManager.LayoutParams.FLAG_NOT_FOCUSABLE | WindowManager.LayoutParams.FLAG_NOT_TOUCH_MODAL | more,
                PixelFormat.TRANSLUCENT);
    }

    /** Takes the bar out of the way of her own touches, and out of the picture if hidden, or puts it back. */
    private void aside(boolean away, boolean hidden) {
        onMain(() -> {
            if (bar == null) return;
            bar.setVisibility(hidden ? View.INVISIBLE : View.VISIBLE);
            if (away) place.flags |= WindowManager.LayoutParams.FLAG_NOT_TOUCHABLE;
            else place.flags &= ~WindowManager.LayoutParams.FLAG_NOT_TOUCHABLE;
            windows.updateViewLayout(bar, place);
            if (away) unpoint();
        });
    }

    private void unpoint() {
        if (ring != null) windows.removeView(ring);
        ring = null;
    }

    // ---- What she calls, on her own thread

    private void onMain(Runnable run) {
        CountDownLatch done = new CountDownLatch(1);
        main.post(() -> {
            try {
                run.run();
            } finally {
                done.countDown();
            }
        });
        try {
            done.await(3, TimeUnit.SECONDS);
        } catch (InterruptedException e) {
            Thread.currentThread().interrupt();
        }
    }

    private static void sleep(long ms) {
        try {
            Thread.sleep(ms);
        } catch (InterruptedException e) {
            Thread.currentThread().interrupt();
        }
    }

    private Point size() {
        Rect all = windows.getMaximumWindowMetrics().getBounds();
        return new Point(all.width(), all.height());
    }

    /** The app in front, or an empty text. */
    private String front() {
        String top = "";
        // From the top down; her own bar is an overlay and does not count.
        for (AccessibilityWindowInfo w : getWindows()) {
            boolean app = w.getType() == AccessibilityWindowInfo.TYPE_APPLICATION;
            if (!app && w.getType() != AccessibilityWindowInfo.TYPE_SYSTEM) continue;
            AccessibilityNodeInfo root = w.getRoot();
            if (root == null || root.getPackageName() == null) continue;
            if (w.isFocused()) return root.getPackageName().toString();
            if (app && top.isEmpty()) top = root.getPackageName().toString();
        }
        return top;
    }

    /** She never works on her own app: her buttons are for the user. */
    private boolean waitForAnotherApp() {
        for (int i = 0; i < 40 && working; i++) {
            if (!front().equals(getPackageName())) return true;
            sleep(250);
        }
        return false;
    }

    /** Where a tap can give away rights or install something, whatever the button is called. */
    private static boolean guarded(String app) {
        return app.contains("permissioncontroller") || app.contains("packageinstaller");
    }

    /** A picture of the screen and its controls, as JSON. */
    static String look(String nothing) throws JSONException {
        UmeScreen s = service;
        JSONObject seen = new JSONObject();
        if (s == null || !working) return seen.put("error", "She no longer has the screen.").toString();
        if (!s.waitForAnotherApp()) return seen.put("error", "Ume's own app is in front. Open what she should help with.").toString();
        s.aside(true, true);
        try {
            sleep(120);
            Object picture = s.picture();
            if (picture instanceof String) return seen.put("error", picture).toString();
            Bitmap shot = (Bitmap) picture;
            ByteArrayOutputStream jpeg = new ByteArrayOutputStream();
            shot.compress(Bitmap.CompressFormat.JPEG, 75, jpeg);
            seen.put("picture", Base64.encodeToString(jpeg.toByteArray(), Base64.NO_WRAP));
            seen.put("width", shot.getWidth()).put("height", shot.getHeight());
            String front = s.front();
            seen.put("window", s.label(front)).put("guarded", guarded(front));
            JSONArray controls = new JSONArray();
            for (AccessibilityWindowInfo w : s.getWindows()) {
                if (w.getType() != AccessibilityWindowInfo.TYPE_APPLICATION && w.getType() != AccessibilityWindowInfo.TYPE_SYSTEM) continue;
                s.collect(w.getRoot(), controls, s.size(), 0);
            }
            return seen.put("elements", controls).toString();
        } finally {
            s.aside(false, false);
        }
    }

    /** A Bitmap, or a text that says why there is none. */
    private Object picture() {
        for (int attempt = 0; attempt < 3; attempt++) {
            AtomicReference<Object> result = new AtomicReference<>("The screen could not be seen.");
            CountDownLatch done = new CountDownLatch(1);
            takeScreenshot(Display.DEFAULT_DISPLAY, Runnable::run, new TakeScreenshotCallback() {
                @Override public void onSuccess(ScreenshotResult shot) {
                    Bitmap hard = Bitmap.wrapHardwareBuffer(shot.getHardwareBuffer(), shot.getColorSpace());
                    if (hard != null) {
                        Bitmap soft = hard.copy(Bitmap.Config.ARGB_8888, false);
                        int height = Math.min(PICTURE_HEIGHT, soft.getHeight());
                        result.set(Bitmap.createScaledBitmap(soft, soft.getWidth() * height / soft.getHeight(), height, true));
                    }
                    shot.getHardwareBuffer().close();
                    done.countDown();
                }

                @Override public void onFailure(int code) {
                    if (code == ERROR_TAKE_SCREENSHOT_INTERVAL_TIME_SHORT) result.set("again");
                    if (code == ERROR_TAKE_SCREENSHOT_SECURE_WINDOW) {
                        result.set("This screen is protected, as banking and password screens are, so Ume cannot see it.");
                    }
                    done.countDown();
                }
            });
            try {
                done.await(4, TimeUnit.SECONDS);
            } catch (InterruptedException e) {
                Thread.currentThread().interrupt();
            }
            if (!"again".equals(result.get())) return result.get();
            sleep(500);
        }
        return "The screen could not be seen.";
    }

    private void collect(AccessibilityNodeInfo node, JSONArray out, Point size, int depth) throws JSONException {
        if (node == null || out.length() >= MOST || depth > 60 || !node.isVisibleToUser()) return;
        if (getPackageName().contentEquals(node.getPackageName() == null ? "" : node.getPackageName())) return;
        boolean field = node.isEditable();
        if (field || node.isClickable() || node.isCheckable() || node.isLongClickable()) {
            Rect at = new Rect();
            node.getBoundsInScreen(at);
            StringBuilder name = new StringBuilder();
            // What is typed into a password box is never read.
            if (node.isPassword()) name.append("password"); else name(node, name, 0);
            if (node.isCheckable()) name.append(node.isChecked() ? " (on)" : " (off)");
            if (at.intersect(0, 0, size.x, size.y) && at.width() > 1 && at.height() > 1) {
                out.put(new JSONObject()
                        .put("kind", node.isPassword() ? "password box" : field ? "text box" : node.isCheckable() ? "switch" : "button")
                        .put("name", name.toString().trim())
                        .put("x", at.centerX() * 1000 / size.x)
                        .put("y", at.centerY() * 1000 / size.y));
            }
        }
        for (int i = 0; i < node.getChildCount(); i++) collect(node.getChild(i), out, size, depth + 1);
    }

    /** The words on a control: its own, or those of what is inside it. */
    private void name(AccessibilityNodeInfo node, StringBuilder out, int depth) {
        if (node == null || node.isPassword() || out.length() > 80 || depth > 6) return;
        CharSequence own = node.getText() != null && node.getText().length() > 0 ? node.getText() : node.getContentDescription();
        if (own != null && own.length() > 0) {
            String words = own.toString().replaceAll("\\s+", " ").trim();
            out.append(words, 0, Math.min(words.length(), 80)).append(' ');
            return;
        }
        for (int i = 0; i < node.getChildCount(); i++) name(node.getChild(i), out, depth + 1);
    }

    private String label(String app) {
        try {
            PackageManager all = getPackageManager();
            return all.getApplicationLabel(all.getApplicationInfo(app, 0)).toString();
        } catch (PackageManager.NameNotFoundException e) {
            return app;
        }
    }

    /** Rings the spot she is asking about. */
    static String point(String where) throws JSONException {
        UmeScreen s = service;
        if (s == null || !working) return "";
        JSONObject at = new JSONObject(where);
        Point size = s.size();
        int x = at.getInt("x") * size.x / 1000, y = at.getInt("y") * size.y / 1000, r = s.dp(28);
        s.onMain(() -> {
            s.unpoint();
            GradientDrawable circle = new GradientDrawable();
            circle.setShape(GradientDrawable.OVAL);
            circle.setStroke(s.dp(4), DANGER);
            s.ring = new View(s);
            s.ring.setBackground(circle);
            WindowManager.LayoutParams p = s.layer(2 * r, 2 * r,
                    WindowManager.LayoutParams.FLAG_NOT_TOUCHABLE | WindowManager.LayoutParams.FLAG_LAYOUT_NO_LIMITS
                            | WindowManager.LayoutParams.FLAG_LAYOUT_IN_SCREEN);
            p.gravity = Gravity.TOP | Gravity.START;
            p.layoutInDisplayCutoutMode = WindowManager.LayoutParams.LAYOUT_IN_DISPLAY_CUTOUT_MODE_ALWAYS;
            p.setFitInsetsTypes(0);
            p.x = x - r;
            p.y = y - r;
            s.windows.addView(s.ring, p);
        });
        return "";
    }

    /** Does one thing. Returns what went wrong, or an empty text. */
    static String perform(String what) throws JSONException {
        UmeScreen s = service;
        if (s == null || !working) return "The user has taken the screen back.";
        if (s.front().equals(s.getPackageName())) return "Ume's own app is in front; the user is using it.";
        s.aside(true, false);
        String problem;
        try {
            // Android needs a moment to let touches through the bar.
            sleep(80);
            if (!working) return "The user has taken the screen back.";
            problem = s.act(new JSONObject(what));
        } finally {
            s.aside(false, false);
        }
        sleep(problem.isEmpty() ? 700 : 0);
        return problem;
    }

    private String act(JSONObject a) throws JSONException {
        Point size = size();
        float x = a.optInt("x") * size.x / 1000f, y = a.optInt("y") * size.y / 1000f;
        switch (a.getString("do")) {
            case "tap":
                if (a.optBoolean("double")) {
                    String first = stroke(x, y, x, y, 50);
                    sleep(60);
                    return first.isEmpty() ? stroke(x, y, x, y, 50) : first;
                }
                return stroke(x, y, x, y, a.optBoolean("hold") ? 700 : 60);
            case "swipe":
                return stroke(x, y, a.getInt("to_x") * size.x / 1000f, a.getInt("to_y") * size.y / 1000f, 450);
            case "scroll": {
                // Kept off the edges, where a swipe means something else.
                float far = Math.min(0.7f, a.optInt("notches", 3) * 0.12f) * size.y;
                float from = a.optBoolean("down", true) ? Math.min(0.85f * size.y, y + far / 2) : Math.max(0.15f * size.y, y - far / 2);
                float to = a.optBoolean("down", true) ? Math.max(0.12f * size.y, from - far) : Math.min(0.88f * size.y, from + far);
                float middle = Math.max(0.1f * size.x, Math.min(0.9f * size.x, x));
                return stroke(middle, from, middle, to, 500);
            }
            case "type":
                return type(a.getString("text"));
            case "key":
                switch (a.optString("key")) {
                    case "back": return global(GLOBAL_ACTION_BACK);
                    case "home": return global(GLOBAL_ACTION_HOME);
                    case "recents": return global(GLOBAL_ACTION_RECENTS);
                    case "notifications": return global(GLOBAL_ACTION_NOTIFICATIONS);
                    case "enter": return enter();
                    default: return "There is no such button.";
                }
            case "url":
                return open(new Intent(Intent.ACTION_VIEW, Uri.parse(a.getString("url"))));
            case "app":
                return openNamed(a.getString("name"));
            default:
                return "That cannot be done on a phone.";
        }
    }

    private String global(int action) {
        return performGlobalAction(action) ? "" : "Android refused that button.";
    }

    private String stroke(float x, float y, float toX, float toY, long ms) {
        Path path = new Path();
        path.moveTo(Math.max(0, x), Math.max(0, y));
        if (x != toX || y != toY) path.lineTo(Math.max(0, toX), Math.max(0, toY));
        CountDownLatch done = new CountDownLatch(1);
        boolean[] worked = new boolean[1];
        boolean sent = dispatchGesture(
                new GestureDescription.Builder().addStroke(new GestureDescription.StrokeDescription(path, 0, ms)).build(),
                new GestureResultCallback() {
                    @Override public void onCompleted(GestureDescription g) {
                        worked[0] = true;
                        done.countDown();
                    }

                    @Override public void onCancelled(GestureDescription g) { done.countDown(); }
                }, main);
        try {
            if (sent) done.await(ms + 2000, TimeUnit.MILLISECONDS);
        } catch (InterruptedException e) {
            Thread.currentThread().interrupt();
        }
        return worked[0] ? "" : "The touch was interrupted.";
    }

    private AccessibilityNodeInfo field() {
        return findFocus(AccessibilityNodeInfo.FOCUS_INPUT);
    }

    private String type(String words) {
        AccessibilityNodeInfo field = field();
        if (field == null || !field.isEditable()) return "No text box is chosen; tap one first.";
        if (field.isPassword()) return "That is a password box. Ask the user to type it themself.";
        boolean go = words.endsWith("\n");
        if (go) words = words.substring(0, words.length() - 1);
        String now = field.isShowingHintText() || field.getText() == null ? "" : field.getText().toString();
        int from = field.getTextSelectionStart(), to = field.getTextSelectionEnd();
        if (from < 0 || to < from || to > now.length()) from = to = now.length();
        Bundle text = new Bundle();
        text.putCharSequence(AccessibilityNodeInfo.ACTION_ARGUMENT_SET_TEXT_CHARSEQUENCE, now.substring(0, from) + words + now.substring(to));
        if (!field.performAction(AccessibilityNodeInfo.ACTION_SET_TEXT, text)) return "This text box does not take text from her.";
        if (!go) return "";
        sleep(200);
        return enter();
    }

    private String enter() {
        AccessibilityNodeInfo field = field();
        if (field == null) return "No text box is chosen.";
        return field.performAction(AccessibilityNodeInfo.AccessibilityAction.ACTION_IME_ENTER.getId())
                ? "" : "Enter does nothing here; tap the button on screen instead.";
    }

    private String open(Intent intent) {
        try {
            startActivity(intent.addFlags(Intent.FLAG_ACTIVITY_NEW_TASK));
            sleep(1000);
            return "";
        } catch (RuntimeException e) {
            return "Nothing on this phone opens that.";
        }
    }

    private String openNamed(String wanted) {
        PackageManager all = getPackageManager();
        String name = wanted.toLowerCase(Locale.ROOT).trim();
        List<ResolveInfo> apps = all.queryIntentActivities(new Intent(Intent.ACTION_MAIN).addCategory(Intent.CATEGORY_LAUNCHER), 0);
        ResolveInfo best = null;
        int closeness = 0;
        for (ResolveInfo app : apps) {
            String label = app.loadLabel(all).toString().toLowerCase(Locale.ROOT).trim();
            int close = label.equals(name) ? 3 : label.startsWith(name) ? 2 : label.contains(name) ? 1 : 0;
            if (close > closeness && !app.activityInfo.packageName.equals(getPackageName())) {
                best = app;
                closeness = close;
            }
        }
        if (best == null) return "There is no app called " + wanted + ".";
        Intent start = all.getLaunchIntentForPackage(best.activityInfo.packageName);
        return start == null ? "That app cannot be opened." : open(start);
    }

    // ---- Pieces

    private int dp(float n) { return Math.round(n * getResources().getDisplayMetrics().density); }

    private TextView text(float size, int color) {
        TextView t = new TextView(this);
        t.setTextSize(size);
        t.setTextColor(color);
        return t;
    }

    private Button button(String s, int fill, int ink, Runnable run) {
        Button b = new Button(this);
        b.setText(s);
        b.setAllCaps(false);
        b.setTextSize(14);
        b.setTextColor(ink);
        b.setBackground(new android.graphics.drawable.RippleDrawable(ColorStateList.valueOf(0x30000000), shape(fill, 18), null));
        b.setStateListAnimator(null);
        b.setMinWidth(0);
        b.setMinimumWidth(0);
        b.setMinHeight(dp(44));
        b.setMinimumHeight(dp(44));
        b.setPadding(dp(16), 0, dp(16), 0);
        b.setOnClickListener(v -> run.run());
        return b;
    }

    private LinearLayout.LayoutParams besideTop() {
        LinearLayout.LayoutParams at = new LinearLayout.LayoutParams(-2, -2);
        at.leftMargin = dp(6);
        return at;
    }

    private LinearLayout.LayoutParams beside() {
        LinearLayout.LayoutParams at = new LinearLayout.LayoutParams(-2, -2);
        at.leftMargin = dp(8);
        at.topMargin = dp(4);
        return at;
    }

    private GradientDrawable shape(int color, float radius) {
        GradientDrawable d = new GradientDrawable();
        d.setColor(color);
        d.setCornerRadius(dp(radius));
        return d;
    }
}
