package app.beside.phone;

import android.app.Notification;
import android.content.Context;
import android.content.SharedPreferences;
import java.util.Collection;
import java.util.HashSet;
import java.util.List;
import java.util.Set;

/** Which notifications the user wants on the PC. */
final class Choices {
    enum Type {
        MESSAGES("Messages"),
        CALLS("Calls"),
        EMAIL("Email"),
        OTHER("Everything else");

        final String label;

        Type(String label) {
            this.label = label;
        }

        static Type of(Notification notification) {
            String category = notification.category == null ? "" : notification.category;
            switch (category) {
                case Notification.CATEGORY_MESSAGE:
                    return MESSAGES;
                case Notification.CATEGORY_CALL:
                case Notification.CATEGORY_MISSED_CALL:
                    return CALLS;
                case Notification.CATEGORY_EMAIL:
                    return EMAIL;
                default:
                    return OTHER;
            }
        }
    }

    private static final String MUTED_APPS = "muted_apps";
    private static final String MUTED_TYPES = "muted_types";

    private final SharedPreferences saved;

    Choices(Context context) {
        saved = context.getSharedPreferences("choices", Context.MODE_PRIVATE);
    }

    boolean allowsApp(String packageName) {
        return !muted(MUTED_APPS).contains(packageName);
    }

    boolean allowsType(Type type) {
        return !muted(MUTED_TYPES).contains(type.name());
    }

    void setApp(String packageName, boolean allowed) {
        set(MUTED_APPS, List.of(packageName), allowed);
    }

    void setType(Type type, boolean allowed) {
        set(MUTED_TYPES, List.of(type.name()), allowed);
    }

    void setApps(Collection<String> packageNames, boolean allowed) {
        set(MUTED_APPS, packageNames, allowed);
    }

    void forget() {
        saved.edit().clear().apply();
    }

    private Set<String> muted(String list) {
        return saved.getStringSet(list, Set.of());
    }

    private void set(String list, Collection<String> items, boolean allowed) {
        Set<String> muted = new HashSet<>(muted(list));
        if (allowed) {
            muted.removeAll(items);
        } else {
            muted.addAll(items);
        }
        saved.edit().putStringSet(list, muted).apply();
    }
}
