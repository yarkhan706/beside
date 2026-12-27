package app.beside.phone;

import android.app.KeyguardManager;
import android.content.BroadcastReceiver;
import android.content.Context;
import android.content.Intent;
import android.content.IntentFilter;
import android.hardware.display.DisplayManager;
import android.os.Handler;
import android.os.Looper;
import android.util.Log;
import android.view.Display;
import org.json.JSONException;
import org.json.JSONObject;

/** Tells the PC whether someone is using the phone itself: unlocked, with its own screen on. */
final class PhoneUse {
    /**
     * Android may not say that the phone's screen went off while an app is open on the PC, because
     * that app's screen is still on. So look again for as long as the phone is in use.
     */
    private static final int CHECK_MILLIS = 2000;

    private final Handler main = new Handler(Looper.getMainLooper());
    private final Runnable check = this::check;
    private final Display screen;
    private final KeyguardManager lock;
    private boolean inUse;

    PhoneUse(Context context) {
        screen = context.getSystemService(DisplayManager.class).getDisplay(Display.DEFAULT_DISPLAY);
        lock = context.getSystemService(KeyguardManager.class);
        IntentFilter changes = new IntentFilter(Intent.ACTION_USER_PRESENT);
        changes.addAction(Intent.ACTION_SCREEN_ON);
        changes.addAction(Intent.ACTION_SCREEN_OFF);
        context.registerReceiver(new BroadcastReceiver() {
            @Override
            public void onReceive(Context receiver, Intent change) {
                check();
            }
        }, changes);
    }

    /** For a PC that just connected. */
    void tell() {
        main.post(() -> {
            inUse = isInUse(screen.getState(), lock.isKeyguardLocked());
            send();
            checkLater();
        });
    }

    static boolean isInUse(int screenState, boolean isLocked) {
        return screenState == Display.STATE_ON && !isLocked;
    }

    private void check() {
        boolean now = isInUse(screen.getState(), lock.isKeyguardLocked());
        if (now != inUse) {
            inUse = now;
            send();
        }
        checkLater();
    }

    private void checkLater() {
        main.removeCallbacks(check);
        if (inUse && PcLink.INSTANCE.isConnected()) {
            main.postDelayed(check, CHECK_MILLIS);
        }
    }

    private void send() {
        try {
            PcLink.INSTANCE.send(new JSONObject().put("type", "in_use").put("value", inUse));
        } catch (JSONException impossible) {
            Log.w("Beside", "Could not tell whether the phone is in use", impossible);
        }
    }
}
