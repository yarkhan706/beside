package app.beside.phone;

import android.app.Activity;
import android.content.Intent;
import android.net.Uri;
import android.os.Bundle;
import android.view.Gravity;
import android.view.MotionEvent;
import android.view.VelocityTracker;
import android.view.View;
import android.view.WindowInsets;
import android.widget.Button;
import android.widget.FrameLayout;
import android.widget.LinearLayout;
import android.widget.TextView;
import java.util.ArrayList;
import java.util.List;
import java.util.Set;

/** Appears over the Share menu, sends what was shared to the PC and shows how far it is. */
public final class ShareActivity extends Activity {
    private static final int REFRESH_MILLIS = 100;
    private static final int STAY_MILLIS = 1400;
    /** More rows than this would not fit on the screen. */
    private static final int MAX_ROWS = 4;
    private static final int RESISTANCE = 6;
    private static final float GLIDE_SECONDS = 0.15f;

    private LinearLayout sheet;
    private TextView title;
    private ConnectionView connection;
    private TransferList transfers;
    private Button close;
    private Set<Integer> sending = Set.of();
    private boolean closing;
    private final VelocityTracker fingerSpeed = VelocityTracker.obtain();
    private float heldAt;

    @Override
    protected void onCreate(Bundle state) {
        super.onCreate(state);
        PcLink.INSTANCE.start(this);
        buildSheet(new Look(this));
        if (state != null) {
            // Turning the phone would send everything again. The Activity tab still shows it.
            finish();
            return;
        }
        // Stays open until the files are opened, because Android takes back access afterwards.
        new Thread(() -> {
            Outbox.Result result = share(getIntent());
            runOnUiThread(() -> follow(result));
        }, "beside-share").start();
        refresh();
    }

    private void buildSheet(Look look) {
        FrameLayout screen = new FrameLayout(this);
        sheet = look.column();
        connection = new ConnectionView(this, look, 84);
        title = look.body("Connecting to your PC…");
        title.setGravity(Gravity.CENTER);
        title.setPadding(0, look.pixels(12), 0, look.pixels(12));
        title.setAccessibilityLiveRegion(View.ACCESSIBILITY_LIVE_REGION_POLITE);
        transfers = new TransferList(this, look, screen);
        close = look.quietButton("Continue in background", 0, this::close);
        sheet.setBackground(look.rounded(look.colors.card, 32));
        sheet.setPadding(look.pixels(18), look.pixels(10), look.pixels(18), look.pixels(14));
        sheet.setOnTouchListener(this::drag);
        sheet.addView(handle(look));
        sheet.addView(connection);
        sheet.addView(title);
        sheet.addView(transfers.view);
        sheet.addView(look.space(8));
        sheet.addView(close);

        screen.setBackgroundColor(0x80000000);
        screen.setOnClickListener(view -> close());
        FrameLayout.LayoutParams bottom = new FrameLayout.LayoutParams(
                FrameLayout.LayoutParams.MATCH_PARENT, FrameLayout.LayoutParams.WRAP_CONTENT, Gravity.BOTTOM);
        int margin = look.pixels(10);
        bottom.setMargins(margin, margin, margin, margin);
        screen.addView(sheet, bottom);
        screen.setOnApplyWindowInsetsListener((view, insets) -> {
            view.setPadding(0, 0, 0, insets.getInsets(WindowInsets.Type.systemBars()).bottom);
            return WindowInsets.CONSUMED;
        });
        getWindow().setDecorFitsSystemWindows(false);
        setContentView(screen);
        screen.setAlpha(0);
        Motion.move(screen, View.ALPHA, 1, Spring.Pace.FADE);
        sheet.post(() -> {
            Motion.put(sheet, View.TRANSLATION_Y, sheet.getHeight());
            Motion.move(sheet, View.TRANSLATION_Y, 0, Spring.Pace.TRAILING);
        });
    }

    /** The small line that says the sheet can be pulled down. */
    private View handle(Look look) {
        View handle = new View(this);
        handle.setBackground(look.rounded(look.colors.raised, 2));
        LinearLayout.LayoutParams place = new LinearLayout.LayoutParams(look.pixels(36), look.pixels(4));
        place.gravity = Gravity.CENTER_HORIZONTAL;
        place.bottomMargin = look.pixels(12);
        handle.setLayoutParams(place);
        return handle;
    }

    /** The sheet follows the finger. Letting go throws it out, or lets it spring back. */
    private boolean drag(View view, MotionEvent event) {
        float finger = event.getRawY();
        switch (event.getActionMasked()) {
            case MotionEvent.ACTION_DOWN:
                heldAt = finger - sheet.getTranslationY();
                finger(event).clear();
                break;
            case MotionEvent.ACTION_MOVE:
                float moved = finger - heldAt;
                Motion.put(sheet, View.TRANSLATION_Y, moved > 0 ? moved : moved / RESISTANCE);
                break;
            case MotionEvent.ACTION_UP:
            case MotionEvent.ACTION_CANCEL:
                fingerSpeed.computeCurrentVelocity(1000);
                float speed = fingerSpeed.getYVelocity();
                // Where it would end up if it kept sliding for a moment.
                if (sheet.getTranslationY() + speed * GLIDE_SECONDS > sheet.getHeight() / 2f) {
                    close(speed);
                } else {
                    Motion.move(sheet, View.TRANSLATION_Y, 0, Spring.Pace.TRAILING, speed, null);
                }
                return true;
            default:
                return true;
        }
        finger(event);
        return true;
    }

    /** Measures how fast the finger moves on the screen, not on the sheet that moves along. */
    private VelocityTracker finger(MotionEvent event) {
        MotionEvent onScreen = MotionEvent.obtain(event);
        onScreen.setLocation(event.getRawX(), event.getRawY());
        fingerSpeed.addMovement(onScreen);
        onScreen.recycle();
        return fingerSpeed;
    }

    private void follow(Outbox.Result result) {
        sending = result.sending;
        Motion.say(title, result.message);
        if (sending.isEmpty()) {
            close.setText("Close");
        }
    }

    private void refresh() {
        if (closing || isDestroyed()) {
            return;
        }
        int[] rows = {0};
        transfers.refresh(item -> sending.contains(item.id) && item.state == History.State.SENDING && rows[0]++ < MAX_ROWS);
        List<History.Item> mine = History.get(this).items();
        mine.removeIf(item -> !sending.contains(item.id));
        long left = mine.stream().filter(item -> item.state == History.State.SENDING).count();
        connection.show(PcLink.INSTANCE.isConnected(), left > 0);
        if (!sending.isEmpty() && left == 0) {
            finishWith(mine);
        } else {
            sheet.postDelayed(this::refresh, REFRESH_MILLIS);
        }
    }

    private void finishWith(List<History.Item> done) {
        long failed = done.stream().filter(item -> item.state == History.State.FAILED).count();
        close.setText("Done");
        if (failed > 0) {
            Motion.say(title, done.size() == 1 ? "It didn't arrive. Try again" : failed + " of " + done.size() + " didn't arrive. Try again");
            return;
        }
        Motion.say(title, "It's on your PC");
        sheet.postDelayed(this::close, STAY_MILLIS);
    }

    private void close() {
        close(0);
    }

    private void close(float speed) {
        if (closing) {
            return;
        }
        closing = true;
        Motion.move((View) sheet.getParent(), View.ALPHA, 0, Spring.Pace.FADE, 0, this::finish);
        Motion.move(sheet, View.TRANSLATION_Y, sheet.getHeight(), Spring.Pace.TRAILING, speed, null);
    }

    @Override
    @SuppressWarnings("deprecation") // The replacement needs Android 13.
    public void onBackPressed() {
        close();
    }

    @Override
    public void finish() {
        super.finish();
        overridePendingTransition(0, 0);
    }

    private Outbox.Result share(Intent intent) {
        List<Uri> files = sharedFiles(intent);
        if (!files.isEmpty()) {
            return Outbox.sendFiles(this, files);
        }
        CharSequence text = intent.getCharSequenceExtra(Intent.EXTRA_TEXT);
        return Outbox.sendText(text == null ? "" : text.toString());
    }

    @SuppressWarnings("deprecation") // The replacement needs Android 13.
    private static List<Uri> sharedFiles(Intent intent) {
        if (Intent.ACTION_SEND_MULTIPLE.equals(intent.getAction())) {
            ArrayList<Uri> files = intent.getParcelableArrayListExtra(Intent.EXTRA_STREAM);
            return files == null ? List.of() : files;
        }
        Uri file = intent.getParcelableExtra(Intent.EXTRA_STREAM);
        return file == null ? List.of() : List.of(file);
    }
}
