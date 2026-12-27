package app.beside.phone;

import android.app.Notification;
import android.os.Bundle;
import android.os.Parcelable;
import java.util.ArrayList;
import java.util.List;
import org.json.JSONArray;
import org.json.JSONException;
import org.json.JSONObject;

/** A chat has one notification for all its unread messages. This finds the ones before the newest. */
final class ChatMessages {
    private static final int MAX_EARLIER = 20;

    private final List<Bundle> messages = new ArrayList<>();

    ChatMessages(Notification notification) {
        Parcelable[] found = notification.extras.getParcelableArray(Notification.EXTRA_MESSAGES);
        for (Parcelable message : found == null ? new Parcelable[0] : found) {
            if (message instanceof Bundle && ((Bundle) message).getCharSequence("text") != null) {
                messages.add((Bundle) message);
            }
        }
    }

    /** When the newest message was sent. Apps repeat a notification without a new message. */
    long newestTime(long otherwise) {
        return messages.isEmpty() ? otherwise : messages.get(messages.size() - 1).getLong("time", otherwise);
    }

    JSONArray earlier() throws JSONException {
        JSONArray earlier = new JSONArray();
        for (int i = Math.max(0, messages.size() - 1 - MAX_EARLIER); i < messages.size() - 1; i++) {
            Bundle message = messages.get(i);
            earlier.put(new JSONObject()
                    .put("text", String.valueOf(message.getCharSequence("text")))
                    .put("time", message.getLong("time")));
        }
        return earlier;
    }
}
