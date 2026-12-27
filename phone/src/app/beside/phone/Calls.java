package app.beside.phone;

import android.app.Notification;
import android.app.PendingIntent;
import java.util.Locale;

/** Finds out from a notification whether it is a call, and how to answer or end it. */
final class Calls {
    enum State { NONE, RINGING, ACTIVE }

    /** Values of Notification.EXTRA_CALL_TYPE, which Android does not name for apps. */
    private static final int INCOMING = 1;
    private static final int ONGOING = 2;
    private static final int SCREENING = 3;
    /** For apps that do not mark their buttons, if they are in English. */
    private static final String[] ANSWER_LABELS = {"answer", "accept"};
    private static final String[] END_LABELS = {"decline", "reject", "hang up", "end call"};

    private Calls() {}

    static State state(Notification notification) {
        if (!Notification.CATEGORY_CALL.equals(notification.category)) {
            return State.NONE;
        }
        return state(
                notification.extras.getInt(Notification.EXTRA_CALL_TYPE, 0),
                answer(notification) != null,
                notification.fullScreenIntent != null,
                (notification.flags & Notification.FLAG_ONGOING_EVENT) != 0);
    }

    static State state(int type, boolean canBeAnswered, boolean fillsTheScreen, boolean isOngoing) {
        switch (type) {
            case INCOMING:
            case SCREENING:
                return State.RINGING;
            case ONGOING:
                return State.ACTIVE;
            default:
                if (canBeAnswered || fillsTheScreen) {
                    return State.RINGING;
                }
                return isOngoing ? State.ACTIVE : State.NONE;
        }
    }

    static PendingIntent answer(Notification notification) {
        PendingIntent marked = notification.extras.getParcelable(Notification.EXTRA_ANSWER_INTENT);
        return marked != null ? marked : button(notification, ANSWER_LABELS);
    }

    static PendingIntent end(Notification notification) {
        PendingIntent decline = notification.extras.getParcelable(Notification.EXTRA_DECLINE_INTENT);
        PendingIntent hangUp = notification.extras.getParcelable(Notification.EXTRA_HANG_UP_INTENT);
        PendingIntent marked = state(notification) == State.ACTIVE && hangUp != null ? hangUp : decline != null ? decline : hangUp;
        return marked != null ? marked : button(notification, END_LABELS);
    }

    private static PendingIntent button(Notification notification, String[] labels) {
        if (notification.actions != null) {
            for (Notification.Action action : notification.actions) {
                if (action.title != null && saysOneOf(action.title.toString(), labels)) {
                    return action.actionIntent;
                }
            }
        }
        return null;
    }

    static boolean saysAnswer(String label) {
        return saysOneOf(label, ANSWER_LABELS);
    }

    private static boolean saysOneOf(String label, String[] wanted) {
        String said = label.toLowerCase(Locale.ROOT);
        for (String word : wanted) {
            if (said.contains(word)) {
                return true;
            }
        }
        return false;
    }
}
