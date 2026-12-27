package app.beside.phone;

import android.app.Activity;
import android.app.AlertDialog;
import android.app.NotificationManager;
import android.app.UiModeManager;
import android.content.ActivityNotFoundException;
import android.content.ClipData;
import android.content.ComponentName;
import android.content.Intent;
import android.content.SharedPreferences;
import android.graphics.Insets;
import android.net.Uri;
import android.os.Build;
import android.os.Bundle;
import android.provider.Settings;
import android.view.Gravity;
import android.view.View;
import android.view.WindowInsets;
import android.view.WindowInsetsController;
import android.widget.Button;
import android.widget.EditText;
import android.widget.LinearLayout;
import android.widget.TextView;
import android.widget.Toast;
import java.util.ArrayList;
import java.util.List;
import java.util.function.Predicate;

/** Beside on the phone: send, see what was sent, choose notifications, and settings. */
public final class MainActivity extends Activity {
    private static final int REFRESH_MILLIS = 1000;
    private static final int REFRESH_WHILE_SENDING_MILLIS = 100;
    private static final int PICK_FILES = 1;
    private static final String TAB = "tab";
    private static final String MESSAGE = "message";
    private static final String APPEARANCE = "appearance";
    private static final String[] TITLES = {"Send", "Activity", "Notifications", "Settings"};
    private static final int[] ICONS = {R.drawable.ic_send, R.drawable.ic_activity, R.drawable.ic_bell, R.drawable.ic_settings};
    private static final int[] NIGHT_MODES = {UiModeManager.MODE_NIGHT_AUTO, UiModeManager.MODE_NIGHT_NO, UiModeManager.MODE_NIGHT_YES};

    private Look look;
    private Pager pages;
    private int tab;
    private TextView title;
    private ConnectionView connection;
    private TextView status;
    private Button link;
    private Button allow;
    private EditText message;
    private TransferList sendingNow;
    private TransferList activity;
    private View nothingSent;
    private Pager.Choice activityChoice;
    private LinearLayout clear;
    private int activityFilter;
    private TextView accessState;
    private View forgetting;
    private View pairing;
    private int timesForgotten;
    private final Runnable refresh = this::refresh;

    @Override
    protected void onCreate(Bundle state) {
        super.onCreate(state);
        look = new Look(this);
        PcLink.INSTANCE.start(this);
        timesForgotten = PcLink.INSTANCE.timesForgotten();
        tab = state == null ? 0 : state.getInt(TAB);

        title = look.title(TITLES[tab]);
        title.setPadding(look.pixels(24), look.pixels(18), look.pixels(24), look.pixels(10));
        NotificationsPage notifications = new NotificationsPage(this, look);
        pages = new Pager(this, look, tab, this::tabChanged);
        pages.addPage(sendPage(state == null ? "" : state.getString(MESSAGE)), null);
        View activityPage = activityPage();
        pages.addPage(activityPage, activityChoice);
        pages.addPage(notifications.view, notifications.choice);
        pages.addPage(settingsPage(), null);
        TabBar tabs = new TabBar(this, look, tab, pages::show);
        pages.follow(tabs);
        for (int i = 0; i < TITLES.length; i++) {
            tabs.addTab(TITLES[i], ICONS[i]);
        }

        LinearLayout screen = look.column();
        screen.setBackgroundColor(look.colors.background);
        screen.addView(title);
        screen.addView(pages, new LinearLayout.LayoutParams(LinearLayout.LayoutParams.MATCH_PARENT, 0, 1));
        screen.addView(tabs);
        screen.setOnApplyWindowInsetsListener(MainActivity::keepClearOfSystemBars);
        getWindow().setDecorFitsSystemWindows(false);
        setContentView(screen);
        int darkIcons = WindowInsetsController.APPEARANCE_LIGHT_STATUS_BARS | WindowInsetsController.APPEARANCE_LIGHT_NAVIGATION_BARS;
        screen.getWindowInsetsController().setSystemBarsAppearance(look.isDark ? 0 : darkIcons, darkIcons);
        new Thread(notifications::loadApps, "beside-apps").start();
    }

    private void tabChanged(int index, int from) {
        Motion.retitle(title, TITLES[index], from, look);
        tab = index;
        showTransfers();
    }

    private View sendPage(String typed) {
        LinearLayout page = look.column();
        connection = new ConnectionView(this, look, 150);
        page.addView(connection);
        status = look.detail("");
        status.setGravity(Gravity.CENTER);
        status.setPadding(look.pixels(20), look.pixels(8), look.pixels(20), look.pixels(14));
        page.addView(status);
        allow = look.mainButton("Allow notification access", 0, this::openNotificationAccess);
        page.addView(allow);
        link = look.quietButton("Disconnect", 0, this::toggleLink);
        page.addView(link);
        LinearLayout pair = look.card();
        pair.addView(look.body("Connect a PC"));
        TextView steps = look.detail("Open Beside on your PC. It shows a QR code.\n\n"
                + "Press the button below, turn on Wireless debugging, open it, tap Pair device with QR code and scan.");
        steps.setPadding(0, look.pixels(6), 0, look.pixels(8));
        pair.addView(steps);
        pair.addView(look.mainButton("Open Wireless debugging", 0, this::openWirelessDebugging));
        pairing = look.column();
        ((LinearLayout) pairing).addView(pair);
        ((LinearLayout) pairing).addView(look.space(14));
        page.addView(pairing);

        LinearLayout card = look.card();
        card.addView(look.mainButton("Choose files", R.drawable.ic_files, this::pickFiles));
        message = look.input("Type or paste text");
        message.setText(typed);
        card.addView(message);
        card.addView(look.quietButton("Send text", R.drawable.ic_send, this::sendMessage));
        page.addView(card);
        page.addView(look.space(14));
        sendingNow = new TransferList(this, look, page);
        page.addView(sendingNow.view);
        return look.page(page);
    }

    private void toggleLink() {
        if (PcLink.INSTANCE.isPaused()) {
            PcLink.INSTANCE.connect();
        } else {
            PcLink.INSTANCE.disconnect();
        }
        refresh();
    }

    /** Only Android's own scanner can pair, and an app cannot open it directly. */
    private void openWirelessDebugging() {
        boolean isDeveloper = Settings.Global.getInt(getContentResolver(), Settings.Global.DEVELOPMENT_SETTINGS_ENABLED, 0) != 0;
        if (!isDeveloper) {
            Toast.makeText(this, "Tap Build number seven times. Then come back and press this again.", Toast.LENGTH_LONG).show();
        }
        Intent page = new Intent(isDeveloper ? Settings.ACTION_APPLICATION_DEVELOPMENT_SETTINGS : Settings.ACTION_DEVICE_INFO_SETTINGS);
        // Android's settings scroll to this line. Others ignore it.
        page.putExtra(":settings:fragment_args_key", isDeveloper ? "toggle_adb_wireless" : "build_number");
        try {
            startActivity(page);
        } catch (ActivityNotFoundException missing) {
            startActivity(new Intent(Settings.ACTION_SETTINGS));
        }
    }

    private void askToForget() {
        int theme = look.isDark ? android.R.style.Theme_DeviceDefault_Dialog_Alert : android.R.style.Theme_DeviceDefault_Light_Dialog_Alert;
        new AlertDialog.Builder(this, theme)
                .setTitle("Forget your PC?")
                .setMessage("This clears the PC's name, your lists and choices in Beside, here and on the PC. Files stay. "
                        + "To connect again, you need a new pairing code.\n\n"
                        + "Android keeps its own permission for the PC. To remove that too, open Developer options, "
                        + "Wireless debugging, choose the PC and tap Forget.")
                .setNegativeButton("Cancel", null)
                .setPositiveButton("Forget", (dialog, button) -> {
                    PcLink.INSTANCE.forget();
                    refresh();
                })
                .show();
    }

    private View activityPage() {
        LinearLayout page = look.column();
        Segments segments = new Segments(this, look, new String[] {"All", "Sending", "Done"}, 0, index -> {
            activityFilter = index;
            showTransfers();
        });
        page.addView(segments);
        page.addView(look.space(14));
        LinearLayout sent = look.column();
        page.addView(sent);
        activityChoice = new Pager.Choice(segments, sent);
        activity = new TransferList(this, look, page);
        sent.addView(activity.view);
        TextView empty = look.detail("Nothing here. Send something from the Send tab, or use Share in any app and choose Beside.");
        empty.setGravity(Gravity.CENTER);
        empty.setPadding(look.pixels(24), look.pixels(60), look.pixels(24), look.pixels(60));
        nothingSent = empty;
        sent.addView(empty);
        clear = look.column();
        clear.addView(look.quietButton("Clear this list", 0, () -> {
            History.get(this).clear();
            showTransfers();
        }));
        TextView hint = look.detail("This does not delete any files.");
        hint.setGravity(Gravity.CENTER);
        hint.setPadding(0, look.pixels(6), 0, 0);
        clear.addView(hint);
        sent.addView(clear);
        return look.page(page);
    }

    private View settingsPage() {
        LinearLayout page = look.column();
        if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.S) {
            SharedPreferences saved = getSharedPreferences("settings", MODE_PRIVATE);
            page.addView(look.heading("Look"));
            page.addView(new Segments(this, look, new String[] {"Like Android", "Light", "Dark"}, saved.getInt(APPEARANCE, 0), index -> {
                saved.edit().putInt(APPEARANCE, index).apply();
                // Android remembers this and draws Beside again. The delay lets the mark arrive first.
                title.postDelayed(() -> getSystemService(UiModeManager.class).setApplicationNightMode(NIGHT_MODES[index]), 260);
            }));
        }
        page.addView(look.heading("Notification access"));
        LinearLayout access = look.card();
        accessState = look.detail("");
        accessState.setPadding(0, 0, 0, look.pixels(8));
        access.addView(accessState);
        access.addView(look.quietButton("Open Android's setting", 0, this::openNotificationAccess));
        page.addView(access);
        LinearLayout forget = look.column();
        forget.addView(look.heading("Your PC"));
        LinearLayout forgetCard = look.card();
        TextView forgetDetail = look.detail("Clears everything Beside knows, here and on your PC, so that someone else can start with it.");
        forgetDetail.setPadding(0, 0, 0, look.pixels(8));
        forgetCard.addView(forgetDetail);
        forgetCard.addView(look.quietButton("Disconnect and forget", 0, this::askToForget));
        forget.addView(forgetCard);
        forgetting = forget;
        page.addView(forget);
        page.addView(look.heading("About"));
        LinearLayout about = look.card();
        about.addView(look.detail("Beside works only between this phone and your PC, on the same Wi-Fi. It has no account and no server."));
        page.addView(about);
        return look.page(page);
    }

    @Override
    protected void onSaveInstanceState(Bundle state) {
        super.onSaveInstanceState(state);
        state.putInt(TAB, tab);
        state.putString(MESSAGE, message.getText().toString());
    }

    @Override
    protected void onResume() {
        super.onResume();
        refresh();
    }

    @Override
    protected void onPause() {
        title.removeCallbacks(refresh);
        super.onPause();
    }

    private void refresh() {
        if (timesForgotten != PcLink.INSTANCE.timesForgotten()) {
            // Every switch and choice is back to its start.
            title.removeCallbacks(refresh);
            recreate();
            return;
        }
        boolean connected = PcLink.INSTANCE.isConnected();
        boolean sending = History.get(this).isSending();
        boolean allowed = getSystemService(NotificationManager.class).isNotificationListenerAccessGranted(listener());
        boolean paused = PcLink.INSTANCE.isPaused();
        String pc = PcLink.INSTANCE.pcName();
        forgetting.setVisibility(pc.isEmpty() ? View.GONE : View.VISIBLE);
        String named = pc.isEmpty() ? "your PC" : pc;
        connection.show(connected, sending);
        connection.name(PcLink.phoneName(), pc.isEmpty() && !connected ? "No PC" : pc.isEmpty() ? "Your PC" : pc);
        pairing.setVisibility(pc.isEmpty() && !connected && !paused ? View.VISIBLE : View.GONE);
        link.setVisibility(connected || paused ? View.VISIBLE : View.GONE);
        link.setText(paused ? "Connect" : "Disconnect");
        allow.setVisibility(allowed ? View.GONE : View.VISIBLE);
        if (!allowed) {
            Motion.say(status, "Allow notification access so Beside can show notifications on your PC and keep working after you close it.");
        } else if (paused) {
            Motion.say(status, "Disconnected. Nothing is shared with your PC");
        } else if (connected) {
            Motion.say(status, (sending ? "Sending to " : "Connected to ") + named);
        } else if (pc.isEmpty()) {
            Motion.say(status, "Not connected to a PC");
        } else {
            Motion.say(status, "Waiting for Beside on " + named);
        }
        Motion.say(accessState, allowed
                ? "Allowed. Beside also stays ready in the background."
                : "Not allowed. Notifications don't reach your PC, and Android may stop Beside after you close it.");
        showTransfers();
        title.removeCallbacks(refresh);
        title.postDelayed(refresh, sending ? REFRESH_WHILE_SENDING_MILLIS : REFRESH_MILLIS);
    }

    private void showTransfers() {
        Predicate<History.Item> isSending = item -> item.state == History.State.SENDING;
        sendingNow.refresh(isSending);
        int shown = activity.refresh(activityFilter == 0 ? item -> true : activityFilter == 1 ? isSending : isSending.negate());
        nothingSent.setVisibility(shown == 0 ? View.VISIBLE : View.GONE);
        clear.setVisibility(shown == 0 || activityFilter == 1 ? View.GONE : View.VISIBLE);
    }

    private void pickFiles() {
        Intent picker = new Intent(Intent.ACTION_OPEN_DOCUMENT)
                .addCategory(Intent.CATEGORY_OPENABLE)
                .setType("*/*")
                .putExtra(Intent.EXTRA_ALLOW_MULTIPLE, true);
        startActivityForResult(picker, PICK_FILES);
    }

    @Override
    protected void onActivityResult(int request, int result, Intent picked) {
        super.onActivityResult(request, result, picked);
        if (request != PICK_FILES || result != RESULT_OK || picked == null) {
            return;
        }
        List<Uri> files = new ArrayList<>();
        ClipData several = picked.getClipData();
        if (several != null) {
            for (int i = 0; i < several.getItemCount(); i++) {
                files.add(several.getItemAt(i).getUri());
            }
        } else if (picked.getData() != null) {
            files.add(picked.getData());
        }
        new Thread(() -> report(Outbox.sendFiles(this, files)), "beside-send").start();
    }

    private void sendMessage() {
        String typed = message.getText().toString();
        if (typed.isBlank()) {
            return;
        }
        new Thread(() -> {
            Outbox.Result result = Outbox.sendText(typed);
            report(result);
            runOnUiThread(() -> {
                if (!result.sending.isEmpty() && typed.contentEquals(message.getText())) {
                    message.getText().clear();
                }
            });
        }, "beside-send-text").start();
    }

    private void report(Outbox.Result result) {
        runOnUiThread(() -> {
            // What is on its way already shows on the page.
            if (result.sending.isEmpty()) {
                Toast.makeText(this, result.message, Toast.LENGTH_SHORT).show();
            }
            refresh();
        });
    }

    private void openNotificationAccess() {
        startActivity(new Intent(Settings.ACTION_NOTIFICATION_LISTENER_DETAIL_SETTINGS)
                .putExtra(Settings.EXTRA_NOTIFICATION_LISTENER_COMPONENT_NAME, listener().flattenToString()));
    }

    private ComponentName listener() {
        return new ComponentName(this, NotificationForwarder.class);
    }

    private static WindowInsets keepClearOfSystemBars(View view, WindowInsets insets) {
        Insets bars = insets.getInsets(WindowInsets.Type.systemBars() | WindowInsets.Type.displayCutout() | WindowInsets.Type.ime());
        view.setPadding(bars.left, bars.top, bars.right, bars.bottom);
        return WindowInsets.CONSUMED;
    }
}
