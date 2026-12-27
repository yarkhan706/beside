package app.beside.phone;

import android.animation.ArgbEvaluator;
import android.content.Context;
import android.content.res.ColorStateList;
import android.content.res.Configuration;
import android.graphics.Typeface;
import android.graphics.drawable.Drawable;
import android.graphics.drawable.GradientDrawable;
import android.graphics.drawable.RippleDrawable;
import android.view.MotionEvent;
import android.view.View;
import android.view.ViewGroup.LayoutParams;
import android.widget.Button;
import android.widget.EditText;
import android.widget.LinearLayout;
import android.widget.ScrollView;
import android.widget.TextView;
import java.util.function.Consumer;

/** Builds views that share one look: ink on paper, or paper on ink in the dark. */
final class Look {
    static final class Palette {
        final int background;
        final int card;
        final int raised;
        /** Text and the fluid shapes. */
        final int ink;
        /** What is written on ink. */
        final int onInk;
        final int muted;
        final int problem;

        private Palette(int background, int card, int raised, int ink, int onInk, int muted, int problem) {
            this.background = background;
            this.card = card;
            this.raised = raised;
            this.ink = ink;
            this.onInk = onInk;
            this.muted = muted;
            this.problem = problem;
        }
    }

    private static final Palette DARK =
            new Palette(0xFF000000, 0xFF171716, 0xFF2A2A28, 0xFFE4E2DD, 0xFF0A0A0A, 0xFF94928D, 0xFFFF8A7A);
    private static final Palette LIGHT =
            new Palette(0xFFEFEDE6, 0xFFE2DFD6, 0xFFCFCBBF, 0xFF0A0A0A, 0xFFF6F5F0, 0xFF5E5B54, 0xFFA82A1A);
    private static final float PRESSED_SIZE = 0.96f;

    private static final ArgbEvaluator COLORS = new ArgbEvaluator();

    final Palette colors;
    final boolean isDark;
    private final Context context;

    Look(Context context) {
        this.context = context;
        int night = context.getResources().getConfiguration().uiMode & Configuration.UI_MODE_NIGHT_MASK;
        isDark = night == Configuration.UI_MODE_NIGHT_YES;
        colors = isDark ? DARK : LIGHT;
    }

    static int blend(int from, int to, float part) {
        return (int) COLORS.evaluate(part, from, to);
    }

    int pixels(int dp) {
        return Math.round(dp * context.getResources().getDisplayMetrics().density);
    }

    LinearLayout column() {
        LinearLayout column = new LinearLayout(context);
        column.setOrientation(LinearLayout.VERTICAL);
        return column;
    }

    LinearLayout card() {
        LinearLayout card = column();
        card.setBackground(rounded(colors.card, 26));
        card.setPadding(pixels(18), pixels(14), pixels(18), pixels(14));
        return card;
    }

    TextView title(String content) {
        TextView title = text(content, 30, colors.ink);
        title.setTypeface(Typeface.create("sans-serif", Typeface.BOLD));
        return title;
    }

    TextView heading(String content) {
        TextView heading = text(content, 14, colors.muted);
        heading.setTypeface(Typeface.create("sans-serif-medium", Typeface.NORMAL));
        heading.setPadding(pixels(6), pixels(26), 0, pixels(10));
        heading.setAccessibilityHeading(true);
        return heading;
    }

    TextView body(String content) {
        return text(content, 16, colors.ink);
    }

    TextView detail(String content) {
        return text(content, 13, colors.muted);
    }

    Button mainButton(String label, int icon, Runnable clicked) {
        return button(label, icon, colors.ink, colors.onInk, clicked);
    }

    Button quietButton(String label, int icon, Runnable clicked) {
        return button(label, icon, colors.raised, colors.ink, clicked);
    }

    EditText input(String hint) {
        EditText input = new EditText(context);
        input.setHint(hint);
        input.setTextSize(16);
        input.setTextColor(colors.ink);
        input.setHintTextColor(colors.muted);
        input.setMaxLines(6);
        input.setBackground(rounded(colors.background, 16));
        input.setPadding(pixels(16), pixels(14), pixels(16), pixels(14));
        input.setLayoutParams(spaced());
        return input;
    }

    FluidSwitch toggle(String label, Drawable icon, boolean on, Consumer<Boolean> changed) {
        FluidSwitch toggle = new FluidSwitch(context, this);
        toggle.setText(label);
        toggle.setTextSize(16);
        toggle.setTextColor(colors.ink);
        toggle.setChecked(on);
        if (icon != null) {
            icon.setBounds(0, 0, pixels(34), pixels(34));
            toggle.setCompoundDrawablesRelative(icon, null, null, null);
            toggle.setCompoundDrawablePadding(pixels(16));
        }
        toggle.setOnCheckedChangeListener((view, checked) -> changed.accept(checked));
        return toggle;
    }

    /** Two buttons next to each other. */
    LinearLayout pair(View first, View second) {
        LinearLayout pair = new LinearLayout(context);
        LinearLayout.LayoutParams left = new LinearLayout.LayoutParams(0, LayoutParams.WRAP_CONTENT, 1);
        left.setMarginEnd(pixels(10));
        pair.addView(first, left);
        pair.addView(second, new LinearLayout.LayoutParams(0, LayoutParams.WRAP_CONTENT, 1));
        return pair;
    }

    /** A page that scrolls, with the same margins everywhere. */
    ScrollView page(LinearLayout content) {
        ScrollView page = new ScrollView(context);
        page.setVerticalScrollBarEnabled(false);
        page.setClipToPadding(false);
        page.setPadding(pixels(18), pixels(8), pixels(18), pixels(18));
        page.addView(content);
        return page;
    }

    View space(int height) {
        View space = new View(context);
        space.setLayoutParams(new LinearLayout.LayoutParams(LayoutParams.MATCH_PARENT, pixels(height)));
        return space;
    }

    private TextView text(String content, int size, int color) {
        TextView view = new TextView(context);
        view.setText(content);
        view.setTextSize(size);
        view.setTextColor(color);
        return view;
    }

    private Button button(String label, int icon, int fill, int color, Runnable clicked) {
        Button button = new Button(context);
        button.setText(label);
        button.setAllCaps(false);
        button.setTextSize(16);
        button.setTextColor(color);
        button.setTypeface(Typeface.create("sans-serif-medium", Typeface.NORMAL));
        button.setStateListAnimator(null);
        button.setOnTouchListener(Look::shrinkWhilePressed);
        button.setMinHeight(pixels(52));
        ColorStateList pressed = ColorStateList.valueOf(color & 0x00FFFFFF | 0x26000000);
        button.setBackground(new RippleDrawable(pressed, rounded(fill, 26), null));
        button.setPadding(pixels(20), 0, pixels(20), 0);
        button.setLayoutParams(spaced());
        if (icon != 0) {
            Drawable drawable = context.getDrawable(icon).mutate();
            drawable.setTint(color);
            drawable.setBounds(0, 0, pixels(20), pixels(20));
            button.setCompoundDrawablesRelative(drawable, null, null, null);
        }
        button.setOnClickListener(view -> clicked.run());
        return button;
    }

    private LinearLayout.LayoutParams spaced() {
        LinearLayout.LayoutParams layout = new LinearLayout.LayoutParams(LayoutParams.MATCH_PARENT, LayoutParams.WRAP_CONTENT);
        layout.setMargins(0, pixels(5), 0, pixels(5));
        return layout;
    }

    GradientDrawable rounded(int color, int radius) {
        GradientDrawable shape = new GradientDrawable();
        shape.setColor(color);
        shape.setCornerRadius(pixels(radius));
        return shape;
    }

    /** Lets the click through, and only changes the size. */
    static boolean shrinkWhilePressed(View view, MotionEvent event) {
        int action = event.getActionMasked();
        if (action == MotionEvent.ACTION_DOWN || action == MotionEvent.ACTION_UP || action == MotionEvent.ACTION_CANCEL) {
            float size = action == MotionEvent.ACTION_DOWN ? PRESSED_SIZE : 1;
            Motion.move(view, View.SCALE_X, size, Spring.Pace.QUICK);
            Motion.move(view, View.SCALE_Y, size, Spring.Pace.QUICK);
        }
        return false;
    }
}
