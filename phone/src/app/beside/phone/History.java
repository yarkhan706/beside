package app.beside.phone;

import android.content.Context;
import android.content.SharedPreferences;
import android.os.SystemClock;
import android.util.Log;
import java.util.ArrayList;
import java.util.List;
import java.util.Locale;
import org.json.JSONArray;
import org.json.JSONException;
import org.json.JSONObject;

/** What was sent to the PC and where it ended up, newest first. */
final class History {
    enum State { SENDING, SENT, FAILED }

    static final class Item {
        final int id;
        final String name;
        /** In bytes, or less than 0 when the app that shared it did not say. */
        final long size;
        volatile State state;
        volatile String place;
        private volatile long done;
        private volatile long started;

        Item(int id, String name, long size, State state, String place) {
            this.id = id;
            this.name = name;
            this.size = size;
            this.state = state;
            this.place = place;
        }

        /** From 0 to 1, or less than 0 when it is unknown. */
        float progress() {
            return size <= 0 || done == 0 ? -1 : Math.min(1, (float) done / size);
        }

        private void move(long bytes) {
            if (done == 0) {
                started = SystemClock.elapsedRealtime();
            }
            done += bytes;
        }

        private String describeProgress() {
            if (done == 0) {
                return "Waiting…";
            }
            if (done >= size && size > 0) {
                return "Finishing…";
            }
            String amount = size > 0 ? megabytes(done) + " of " + megabytes(size) + " MB" : megabytes(done) + " MB";
            long elapsed = SystemClock.elapsedRealtime() - started;
            if (elapsed < SPEED_AFTER_MILLIS) {
                return amount;
            }
            double bytesPerSecond = done * 1000.0 / elapsed;
            String speed = amount + " · " + megabytes((long) bytesPerSecond) + " MB/s";
            return size > 0 ? speed + " · " + timeLeft((size - done) / bytesPerSecond) : speed;
        }

        private static String megabytes(long bytes) {
            return String.format(Locale.getDefault(), "%.1f", bytes / 1e6);
        }

        private static String timeLeft(double seconds) {
            return seconds < 60 ? (int) Math.ceil(seconds) + " s left" : (int) Math.ceil(seconds / 60) + " min left";
        }

        String description() {
            switch (state) {
                case SENDING:
                    return describeProgress();
                case SENT:
                    return place;
                default:
                    return "Not sent. Try again";
            }
        }
    }

    private static final int MAX_ITEMS = 100;
    /** Before this, the speed would jump around. */
    private static final int SPEED_AFTER_MILLIS = 700;
    private static final String ITEMS = "items";
    private static History instance;

    private final SharedPreferences saved;
    private final List<Item> items = new ArrayList<>();
    private int version;

    static synchronized History get(Context context) {
        if (instance == null) {
            instance = new History(context.getApplicationContext());
        }
        return instance;
    }

    private History(Context context) {
        saved = context.getSharedPreferences("history", Context.MODE_PRIVATE);
        try {
            JSONArray stored = new JSONArray(saved.getString(ITEMS, "[]"));
            for (int i = 0; i < stored.length(); i++) {
                JSONObject item = stored.getJSONObject(i);
                State state = State.valueOf(item.getString("state"));
                items.add(new Item(item.getInt("id"), item.getString("name"), -1, state, item.optString("place")));
            }
        } catch (JSONException unreadable) {
            Log.w("Beside", "Starting a new history", unreadable);
        }
        failUnfinished();
    }

    synchronized void add(int id, String name, long size) {
        items.add(0, new Item(id, name, size, State.SENDING, ""));
        while (items.size() > MAX_ITEMS) {
            items.remove(items.size() - 1);
        }
        changed();
    }

    /** Counts bytes on their way. This is not worth saving, or a new version. */
    synchronized void move(int id, long bytes) {
        for (Item item : items) {
            if (item.id == id) {
                item.move(bytes);
                return;
            }
        }
    }

    synchronized boolean isSending() {
        for (Item item : items) {
            if (item.state == State.SENDING) {
                return true;
            }
        }
        return false;
    }

    synchronized void finish(int id, State state, String place) {
        for (Item item : items) {
            if (item.id == id) {
                item.state = state;
                item.place = place;
            }
        }
        changed();
    }

    /** Nothing can still be on its way once the PC is gone. */
    synchronized void failUnfinished() {
        for (Item item : items) {
            if (item.state == State.SENDING) {
                item.state = State.FAILED;
            }
        }
        changed();
    }

    synchronized void clear() {
        items.removeIf(item -> item.state != State.SENDING);
        changed();
    }

    synchronized void forget() {
        items.clear();
        changed();
    }

    synchronized List<Item> items() {
        return new ArrayList<>(items);
    }

    /** Changes whenever the list does. */
    synchronized int version() {
        return version;
    }

    private void changed() {
        version++;
        JSONArray stored = new JSONArray();
        try {
            for (Item item : items) {
                stored.put(new JSONObject()
                        .put("id", item.id)
                        .put("name", item.name)
                        .put("state", item.state.name())
                        .put("place", item.place));
            }
        } catch (JSONException error) {
            Log.w("Beside", "Could not save the history", error);
            return;
        }
        saved.edit().putString(ITEMS, stored.toString()).apply();
    }
}
