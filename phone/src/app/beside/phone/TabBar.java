package app.beside.phone;

import android.graphics.Canvas;
import android.graphics.Paint;
import android.graphics.Path;
import android.graphics.drawable.Drawable;
import android.content.Context;
import android.view.HapticFeedbackConstants;
import android.view.View;
import android.view.accessibility.AccessibilityNodeInfo;
import android.widget.Button;
import android.widget.LinearLayout;
import java.util.function.IntConsumer;

/** The tabs at the bottom. A drop flows to the one that is selected, like water. */
final class TabBar extends LinearLayout {
    private static final int ICON_TOP = 14;
    private static final int ICON_SIZE = 24;
    private static final int DROP = 22;
    private static final int HEIGHT = 74;

    private final Look look;
    private final Paint ink = new Paint(Paint.ANTI_ALIAS_FLAG);
    private final Path shape = new Path();
    private final Water water;
    private final IntConsumer chosen;
    private int selected;
    private int pulledTo;
    private float pulled;

    TabBar(Context context, Look look, int selected, IntConsumer chosen) {
        super(context);
        this.look = look;
        this.selected = selected;
        this.chosen = chosen;
        pulledTo = selected;
        water = new Water(look.pixels(DROP));
        ink.setColor(look.colors.ink);
        setWillNotDraw(false);
        setMinimumHeight(look.pixels(HEIGHT));
        setPadding(look.pixels(10), 0, look.pixels(10), 0);
    }

    void addTab(String label, int icon) {
        int index = getChildCount();
        Button tab = new Button(getContext()) {
            @Override
            public void onInitializeAccessibilityNodeInfo(AccessibilityNodeInfo info) {
                super.onInitializeAccessibilityNodeInfo(info);
                info.setSelected(index == selected);
            }
        };
        Drawable drawable = getContext().getDrawable(icon).mutate();
        drawable.setBounds(0, 0, look.pixels(ICON_SIZE), look.pixels(ICON_SIZE));
        tab.setCompoundDrawables(null, drawable, null, null);
        tab.setCompoundDrawablePadding(look.pixels(13));
        tab.setPadding(0, look.pixels(ICON_TOP), 0, 0);
        tab.setText(label);
        tab.setAllCaps(false);
        tab.setTextSize(11);
        tab.setSingleLine(true);
        tab.setBackground(null);
        tab.setStateListAnimator(null);
        tab.setOnTouchListener(Look::shrinkWhilePressed);
        tab.setOnClickListener(view -> {
            view.performHapticFeedback(HapticFeedbackConstants.CLOCK_TICK);
            if (index != selected) {
                chosen.accept(index);
            }
        });
        addView(tab, new LayoutParams(0, look.pixels(HEIGHT), 1));
    }

    /** Moves the drop there without telling anyone. */
    void show(int index) {
        selected = index;
        pulledTo = index;
        invalidate();
    }

    /** Lets the drop follow a finger towards another tab: 0 is not at all, 1 is all the way. */
    void lean(int other, float part) {
        pulledTo = other;
        pulled = part;
        invalidate();
    }

    @Override
    protected void onDraw(Canvas canvas) {
        float drop = look.pixels(DROP);
        if (pulledTo == selected) {
            water.flowTo(middle(selected));
        } else {
            water.lean(middle(selected), middle(pulledTo), pulled);
        }
        water.advance(this);
        float y = look.pixels(ICON_TOP + ICON_SIZE / 2);
        float front = drop * water.frontSize();
        float back = drop * water.backSize();
        shape.rewind();
        Fluid.addPair(shape, water.front(), y, front, water.back(), y, back, Water.REACH);
        float longer = 1 + water.stretch();
        canvas.save();
        canvas.scale(longer, 1 / longer, water.front(), y);
        canvas.drawPath(shape, ink);
        canvas.restore();
        for (int i = 0; i < getChildCount(); i++) {
            Button tab = (Button) getChildAt(i);
            float covered = Math.max(covers(water.front(), front, middle(i)), covers(water.back(), back, middle(i)));
            if (Float.valueOf(covered).equals(tab.getTag())) {
                continue; // Changing the colours draws again, which would never end.
            }
            tab.setTag(covered);
            tab.getCompoundDrawables()[1].setTint(Look.blend(look.colors.muted, look.colors.onInk, covered));
            tab.setTextColor(Look.blend(look.colors.muted, look.colors.ink, covered));
        }
    }

    private float middle(int index) {
        View tab = getChildAt(index);
        return tab.getLeft() + tab.getWidth() / 2f;
    }

    /** How much of an icon a drop covers, from 0 to 1. */
    private float covers(float drop, float radius, float place) {
        return Math.max(0, Math.min(1, (radius - Math.abs(drop - place)) / (look.pixels(DROP) * 0.6f)));
    }
}
