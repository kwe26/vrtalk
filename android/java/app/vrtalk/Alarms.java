package app.vrtalk;

import android.app.AlarmManager;
import android.app.Notification;
import android.app.NotificationChannel;
import android.app.NotificationManager;
import android.app.PendingIntent;
import android.content.BroadcastReceiver;
import android.content.Context;
import android.content.Intent;
import android.media.AudioAttributes;
import android.media.RingtoneManager;
import android.os.Build;
import java.text.DateFormat;
import java.util.Date;
import org.json.JSONArray;
import org.json.JSONException;

/** Rings the alarms Ume has set while the app is closed. Android wakes this up for the next one. */
public final class Alarms extends BroadcastReceiver {
    private static final String CHANNEL = "alarms", RING = "app.vrtalk.RING";

    /** alarms: a list of [seconds since 1970, label]. */
    static void keep(Context context, JSONArray alarms) {
        context.getSharedPreferences("alarms", Context.MODE_PRIVATE).edit().putString("list", alarms.toString()).apply();
        plan(context, alarms, System.currentTimeMillis() / 1000);
    }

    private static JSONArray kept(Context context) {
        try {
            return new JSONArray(context.getSharedPreferences("alarms", Context.MODE_PRIVATE).getString("list", "[]"));
        } catch (JSONException e) {
            return new JSONArray();
        }
    }

    /** Asks Android for the first alarm after this moment. */
    private static void plan(Context context, JSONArray alarms, long after) {
        long next = Long.MAX_VALUE;
        for (int i = 0; i < alarms.length(); i++) {
            long at = alarms.optJSONArray(i).optLong(0);
            if (at > after) next = Math.min(next, at);
        }
        AlarmManager manager = context.getSystemService(AlarmManager.class);
        PendingIntent ring = PendingIntent.getBroadcast(context, 0, new Intent(context, Alarms.class).setAction(RING),
                PendingIntent.FLAG_UPDATE_CURRENT | PendingIntent.FLAG_IMMUTABLE);
        manager.cancel(ring);
        if (next == Long.MAX_VALUE) return;
        if (Build.VERSION.SDK_INT < 31 || manager.canScheduleExactAlarms()) {
            manager.setAlarmClock(new AlarmManager.AlarmClockInfo(next * 1000, open(context)), ring);
        } else {
            manager.setAndAllowWhileIdle(AlarmManager.RTC_WAKEUP, next * 1000, ring);
        }
    }

    private static PendingIntent open(Context context) {
        return PendingIntent.getActivity(context, 1, new Intent(context, MainActivity.class),
                PendingIntent.FLAG_UPDATE_CURRENT | PendingIntent.FLAG_IMMUTABLE);
    }

    @Override public void onReceive(Context context, Intent intent) {
        JSONArray alarms = kept(context);
        long now = System.currentTimeMillis() / 1000;
        // After a restart of the phone or a new version, Android has forgotten them.
        if (!RING.equals(intent.getAction())) {
            plan(context, alarms, now);
            return;
        }
        for (int i = 0; i < alarms.length(); i++) {
            long at = alarms.optJSONArray(i).optLong(0);
            // On screen, Ume rings by herself.
            if (at <= now && at > now - 600 && !MainActivity.onScreen && !rang(context, at)) {
                show(context, at, alarms.optJSONArray(i).optString(1));
            }
        }
        plan(context, alarms, now);
    }

    /** Whether this one was shown before; remembers it if not. */
    private static boolean rang(Context context, long at) {
        android.content.SharedPreferences saved = context.getSharedPreferences("alarms", Context.MODE_PRIVATE);
        if (saved.getLong("rang", 0) >= at) return true;
        saved.edit().putLong("rang", at).apply();
        return false;
    }

    private static void show(Context context, long at, String label) {
        NotificationManager manager = context.getSystemService(NotificationManager.class);
        NotificationChannel channel = new NotificationChannel(CHANNEL, "Alarms and reminders", NotificationManager.IMPORTANCE_HIGH);
        channel.setSound(RingtoneManager.getDefaultUri(RingtoneManager.TYPE_ALARM),
                new AudioAttributes.Builder().setUsage(AudioAttributes.USAGE_ALARM).build());
        channel.enableVibration(true);
        manager.createNotificationChannel(channel);
        manager.notify((int) at, new Notification.Builder(context, CHANNEL)
                .setSmallIcon(R.drawable.bell)
                .setContentTitle(label)
                .setContentText("Ume's reminder for " + DateFormat.getTimeInstance(DateFormat.SHORT).format(new Date(at * 1000)))
                .setCategory(Notification.CATEGORY_ALARM)
                .setContentIntent(open(context))
                .setAutoCancel(true)
                .build());
    }
}
