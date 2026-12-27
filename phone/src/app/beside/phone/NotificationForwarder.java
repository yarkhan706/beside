package app.beside.phone;

import android.app.ActivityOptions;
import android.app.Notification;
import android.app.NotificationManager;
import android.app.PendingIntent;
import android.content.pm.PackageManager;
import android.os.Build;
import android.os.Bundle;
import android.service.notification.NotificationListenerService;
import android.service.notification.StatusBarNotification;
import android.util.Base64;
import android.util.Log;
import java.util.HashMap;
import java.util.Map;
import java.util.function.Function;
import org.json.JSONException;
import org.json.JSONObject;

/** Sends the notifications the user chose to the PC. Android keeps this service running. */
public final class NotificationForwarder extends NotificationListenerService {
    /** What was last sent for each notification, so silent updates are not repeated. */
    private final Map<String, String> sent = new HashMap<>();
    private Choices choices;
    private static volatile NotificationForwarder running;

    /** Gives a PC that just connected what is already on the phone. */
    static void sendCurrent() {
        NotificationForwarder forwarder = running;
        if (forwarder != null) {
            forwarder.getMainExecutor().execute(forwarder::listCurrent);
        }
    }

    /** Clears a notification that the user cleared on the PC. Android keeps those that must stay. */
    static void clear(String key) {
        NotificationForwarder forwarder = running;
        if (forwarder != null) {
            forwarder.cancelNotification(key);
        }
    }

    static void answerCall(String key) {
        press(key, Calls::answer);
    }

    static void endCall(String key) {
        press(key, Calls::end);
    }

    private static void press(String key, Function<Notification, PendingIntent> button) {
        NotificationForwarder forwarder = running;
        if (forwarder != null) {
            forwarder.getMainExecutor().execute(() -> forwarder.pressNow(key, button));
        }
    }

    /** Does what pressing the button on the phone would do. */
    private void pressNow(String key, Function<Notification, PendingIntent> button) {
        StatusBarNotification[] found = running == this ? getActiveNotifications(new String[] {key}) : null;
        PendingIntent intent = found == null || found.length == 0 ? null : button.apply(found[0].getNotification());
        if (intent == null) {
            Log.w("Beside", "This call has no such button");
            return;
        }
        try {
            intent.send(this, 0, null, null, null, null, mayOpenScreen());
        } catch (PendingIntent.CanceledException tooLate) {
            Log.i("Beside", "The call was already over");
        }
    }

    /** Some apps answer by opening their call screen. */
    private static Bundle mayOpenScreen() {
        if (Build.VERSION.SDK_INT < Build.VERSION_CODES.UPSIDE_DOWN_CAKE) {
            return null;
        }
        int allowed = Build.VERSION.SDK_INT >= Build.VERSION_CODES.BAKLAVA
                ? ActivityOptions.MODE_BACKGROUND_ACTIVITY_START_ALLOW_ALWAYS
                : ActivityOptions.MODE_BACKGROUND_ACTIVITY_START_ALLOWED;
        return ActivityOptions.makeBasic().setPendingIntentBackgroundActivityStartMode(allowed).toBundle();
    }

    @Override
    public void onCreate() {
        super.onCreate();
        choices = new Choices(this);
        PcLink.INSTANCE.start(this);
    }

    @Override
    public void onListenerConnected() {
        running = this;
        if (PcLink.INSTANCE.isConnected()) {
            listCurrent();
        }
    }

    @Override
    public void onListenerDisconnected() {
        running = null;
    }

    @Override
    public void onNotificationPosted(StatusBarNotification posted, RankingMap ranking) {
        if (!PcLink.INSTANCE.isConnected()) {
            return;
        }
        if (!isWanted(posted, ranking)) {
            // It may have been wanted before it changed.
            onNotificationRemoved(posted);
            return;
        }
        String content = content(posted);
        if (!content.isBlank() && !content.equals(sent.put(posted.getKey(), content))) {
            send("notification", posted);
        }
    }

    private void listCurrent() {
        if (running != this) {
            return;
        }
        StatusBarNotification[] current = getActiveNotifications();
        RankingMap ranking = getCurrentRanking();
        for (StatusBarNotification posted : current == null ? new StatusBarNotification[0] : current) {
            String content = content(posted);
            if (!content.isBlank() && isWanted(posted, ranking)) {
                sent.put(posted.getKey(), content);
                send("current", posted);
            }
        }
        try {
            PcLink.INSTANCE.send(new JSONObject().put("type", "listed"));
        } catch (JSONException impossible) {
            Log.w("Beside", "Could not finish the list", impossible);
        }
    }

    private static String content(StatusBarNotification posted) {
        String written = title(posted) + "\n" + text(posted);
        if (!written.isBlank()) {
            // Tells a second "ok" from the first one.
            written += "\n" + new ChatMessages(posted.getNotification()).newestTime(0);
        }
        Calls.State call = Calls.state(posted.getNotification());
        return call == Calls.State.NONE ? written : written + "\n" + call;
    }

    private void send(String type, StatusBarNotification posted) {
        try {
            ChatMessages messages = new ChatMessages(posted.getNotification());
            PcLink.INSTANCE.send(new JSONObject()
                    .put("type", type)
                    .put("sent", messages.newestTime(posted.getPostTime()))
                    .put("earlier", messages.earlier())
                    .put("key", posted.getKey())
                    .put("package", posted.getPackageName())
                    .put("app", appName(posted.getPackageName()))
                    .put("title", title(posted))
                    .put("text", text(posted))
                    .put("kind", Choices.Type.of(posted.getNotification()).name())
                    .put("call", Calls.state(posted.getNotification()).name())
                    .put("time", posted.getPostTime())
                    .put("icon", icon(posted.getPackageName())));
        } catch (JSONException error) {
            Log.w("Beside", "Could not describe a notification", error);
        }
    }

    private static String title(StatusBarNotification posted) {
        return String.valueOf(posted.getNotification().extras.getCharSequence(Notification.EXTRA_TITLE, ""));
    }

    private static String text(StatusBarNotification posted) {
        return String.valueOf(posted.getNotification().extras.getCharSequence(Notification.EXTRA_TEXT, ""));
    }

    @Override
    public void onNotificationRemoved(StatusBarNotification removed) {
        if (sent.remove(removed.getKey()) == null) {
            return;
        }
        try {
            PcLink.INSTANCE.send(new JSONObject().put("type", "removed").put("key", removed.getKey()));
        } catch (JSONException error) {
            Log.w("Beside", "Could not describe a removed notification", error);
        }
    }

    private boolean isWanted(StatusBarNotification posted, RankingMap ranking) {
        Notification notification = posted.getNotification();
        Choices.Type type = Choices.Type.of(notification);
        boolean isSummary = (notification.flags & Notification.FLAG_GROUP_SUMMARY) != 0;
        // Android shows a call that goes on without a sound, and it cannot be cleared.
        boolean isCall = Calls.state(notification) != Calls.State.NONE;
        return !isSummary
                && (isCall || (posted.isClearable() && !isSilent(posted.getKey(), ranking)))
                && choices.allowsType(type)
                && choices.allowsApp(posted.getPackageName());
    }

    private static boolean isSilent(String key, RankingMap ranking) {
        Ranking rank = new Ranking();
        return ranking.getRanking(key, rank) && rank.getImportance() < NotificationManager.IMPORTANCE_DEFAULT;
    }

    private String appName(String packageName) {
        PackageManager packages = getPackageManager();
        try {
            return packages.getApplicationLabel(packages.getApplicationInfo(packageName, 0)).toString();
        } catch (PackageManager.NameNotFoundException hidden) {
            return packageName;
        }
    }

    /** Returns a small PNG in Base64, or null if the app has no visible icon. */
    private String icon(String packageName) {
        try {
            return Base64.encodeToString(AppIcons.png(getPackageManager(), packageName), Base64.NO_WRAP);
        } catch (PackageManager.NameNotFoundException hidden) {
            return null;
        }
    }
}
