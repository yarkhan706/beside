package app.beside.phone;

import android.content.Context;
import android.content.pm.PackageManager;
import android.content.pm.ResolveInfo;
import android.graphics.drawable.Drawable;
import android.text.Editable;
import android.text.TextWatcher;
import android.view.View;
import android.widget.EditText;
import android.widget.FrameLayout;
import android.widget.LinearLayout;
import android.widget.TextView;
import java.util.ArrayList;
import java.util.LinkedHashMap;
import java.util.List;
import java.util.Locale;
import java.util.Map;
import java.util.TreeMap;

/** Which notifications the PC gets: by kind, and by app. */
final class NotificationsPage {
    final View view;
    final Pager.Choice choice;

    private final Context context;
    private final Look look;
    private final Choices choices;
    private final LinearLayout kinds;
    private final LinearLayout apps;
    private final LinearLayout appRows;
    private final TextView count;
    private final Map<Choices.Type, FluidSwitch> kindSwitches = new LinkedHashMap<>();
    private final Map<String, FluidSwitch> appSwitches = new LinkedHashMap<>();

    NotificationsPage(Context context, Look look) {
        this.context = context;
        this.look = look;
        choices = new Choices(context);
        kinds = kindsList();
        count = look.detail("Loading apps…");
        appRows = look.card();
        apps = appsList();
        apps.setVisibility(View.GONE);

        LinearLayout page = look.column();
        Segments segments = new Segments(context, look, new String[] {"Kinds", "Apps"}, 0, index ->
            Motion.swap(index == 0 ? apps : kinds, index == 0 ? kinds : apps, index == 0 ? -1 : 1, look));
        page.addView(segments);
        page.addView(look.space(14));
        FrameLayout lists = new FrameLayout(context);
        lists.addView(kinds);
        lists.addView(apps);
        page.addView(lists);
        choice = new Pager.Choice(segments, lists);
        view = look.page(page);
    }

    private LinearLayout kindsList() {
        LinearLayout list = look.column();
        list.addView(selectButtons(this::setAllKinds));
        LinearLayout card = look.card();
        for (Choices.Type type : Choices.Type.values()) {
            FluidSwitch toggle = look.toggle(type.label, null, choices.allowsType(type), on -> choices.setType(type, on));
            kindSwitches.put(type, toggle);
            card.addView(toggle);
        }
        list.addView(look.space(10));
        list.addView(card);
        return list;
    }

    private LinearLayout appsList() {
        LinearLayout list = look.column();
        EditText search = look.input("Search apps");
        search.setSingleLine(true);
        search.setBackground(look.rounded(look.colors.card, 22));
        search.addTextChangedListener(new TextWatcher() {
            @Override
            public void beforeTextChanged(CharSequence text, int start, int before, int after) {}

            @Override
            public void onTextChanged(CharSequence text, int start, int before, int after) {
                showMatching(text.toString());
            }

            @Override
            public void afterTextChanged(Editable text) {}
        });
        list.addView(search);
        list.addView(selectButtons(this::setShownApps));
        count.setPadding(look.pixels(6), look.pixels(10), 0, look.pixels(10));
        list.addView(count);
        list.addView(appRows);
        return list;
    }

    private interface SetAll {
        void to(boolean on);
    }

    private LinearLayout selectButtons(SetAll all) {
        return look.pair(
                look.quietButton("Select all", 0, () -> all.to(true)),
                look.quietButton("Deselect all", 0, () -> all.to(false)));
    }

    private void setAllKinds(boolean on) {
        // Each switch saves its own choice when it changes.
        kindSwitches.values().forEach(toggle -> toggle.setChecked(on));
    }

    /** Only the apps that match the search, so that a group of them can be changed at once. */
    private void setShownApps(boolean on) {
        List<String> shown = new ArrayList<>();
        appSwitches.forEach((packageName, toggle) -> {
            if (toggle.getVisibility() == View.VISIBLE) {
                shown.add(packageName);
            }
        });
        choices.setApps(shown, on);
        shown.forEach(packageName -> appSwitches.get(packageName).setChecked(on));
        updateCount();
    }

    private void showMatching(String search) {
        Motion.rearrange(apps);
        String wanted = search.trim().toLowerCase(Locale.getDefault());
        for (FluidSwitch toggle : appSwitches.values()) {
            boolean matches = toggle.getText().toString().toLowerCase(Locale.getDefault()).contains(wanted);
            toggle.setVisibility(matches ? View.VISIBLE : View.GONE);
        }
    }

    private void updateCount() {
        long on = appSwitches.values().stream().filter(FluidSwitch::isChecked).count();
        count.setText(on + " of " + appSwitches.size() + " apps can show notifications on your PC");
    }

    /** Takes a moment, so call it from a background thread. */
    void loadApps() {
        PackageManager packages = context.getPackageManager();
        // Sorted by name. The package name keeps apps with equal names apart.
        TreeMap<String, String> sorted = new TreeMap<>(String.CASE_INSENSITIVE_ORDER);
        Map<String, Drawable> icons = new LinkedHashMap<>();
        for (ResolveInfo found : AppIcons.launchableApps(packages)) {
            String packageName = found.activityInfo.packageName;
            if (!packageName.equals(context.getPackageName())) {
                sorted.put(found.activityInfo.applicationInfo.loadLabel(packages) + "\n" + packageName, packageName);
                icons.put(packageName, found.activityInfo.applicationInfo.loadIcon(packages));
            }
        }
        context.getMainExecutor().execute(() -> showApps(sorted, icons));
    }

    private void showApps(TreeMap<String, String> sorted, Map<String, Drawable> icons) {
        sorted.forEach((name, packageName) -> {
            String label = name.substring(0, name.length() - packageName.length() - 1);
            FluidSwitch toggle = look.toggle(label, icons.get(packageName), choices.allowsApp(packageName), on -> {
                choices.setApp(packageName, on);
                updateCount();
            });
            appSwitches.put(packageName, toggle);
            appRows.addView(toggle);
        });
        updateCount();
    }
}
