package app.beside.phone;

import android.content.Context;
import android.view.View;
import android.view.ViewGroup;
import android.widget.LinearLayout;
import android.widget.TextView;
import java.util.ArrayList;
import java.util.List;
import java.util.function.Predicate;

/** What was sent, with live progress. Call refresh often while something is being sent. */
final class TransferList {
    final LinearLayout view;

    /** Everything that moves when rows come and go. */
    private final ViewGroup scene;
    private final Context context;
    private final Look look;
    private final List<Row> rows = new ArrayList<>();

    private final class Row {
        final History.Item item;
        final LinearLayout view = look.column();
        final TextView detail = look.detail("");
        final ProgressDrop progress = new ProgressDrop(context, look);

        Row(History.Item item) {
            this.item = item;
            TextView name = look.body(item.name);
            name.setSingleLine(true);
            name.setEllipsize(android.text.TextUtils.TruncateAt.MIDDLE);
            detail.setPadding(0, look.pixels(2), 0, look.pixels(4));
            view.addView(name);
            view.addView(detail);
            view.addView(progress);
            view.setPadding(0, look.pixels(6), 0, look.pixels(6));
            update();
        }

        void update() {
            String description = item.description();
            if (!description.contentEquals(detail.getText())) {
                detail.setText(description);
            }
            boolean failed = item.state == History.State.FAILED;
            detail.setTextColor(failed ? look.colors.problem : look.colors.muted);
            progress.setVisibility(item.state == History.State.SENDING ? View.VISIBLE : View.GONE);
            progress.show(item.progress());
        }
    }

    TransferList(Context context, Look look, ViewGroup scene) {
        this.context = context;
        this.look = look;
        this.scene = scene;
        view = look.card();
    }

    /** Shows the items that match, and returns how many there are. */
    int refresh(Predicate<History.Item> wanted) {
        List<History.Item> items = History.get(context).items();
        items.removeIf(item -> !wanted.test(item));
        if (!items.equals(rows.stream().map(row -> row.item).toList())) {
            Motion.rearrange(scene);
        }
        for (int i = rows.size() - 1; i >= 0; i--) {
            if (!items.contains(rows.get(i).item)) {
                view.removeView(rows.remove(i).view);
            }
        }
        for (int i = 0; i < items.size(); i++) {
            if (i == rows.size() || rows.get(i).item != items.get(i)) {
                Row row = new Row(items.get(i));
                rows.add(i, row);
                view.addView(row.view, i);
            } else {
                rows.get(i).update();
            }
        }
        view.setVisibility(items.isEmpty() ? View.GONE : View.VISIBLE);
        return items.size();
    }
}
