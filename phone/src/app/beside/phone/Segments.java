package app.beside.phone;

import android.content.Context;
import android.graphics.Canvas;
import android.graphics.Paint;
import android.graphics.Path;
import android.view.Gravity;
import android.view.View;
import android.view.accessibility.AccessibilityNodeInfo;
import android.widget.Button;
import android.widget.LinearLayout;
import java.util.function.IntConsumer;

/** A row of choices with one selected. The mark flows to a new one like water. */
final class Segments extends LinearLayout {
    private static final int HEIGHT = 44;
    private static final int INSET = 4;

    private final Look look;
    private final Paint paint = new Paint(Paint.ANTI_ALIAS_FLAG);
    private final Path shape = new Path();
    private final IntConsumer chosen;
    /** Made once the width is known. */
    private Water water;
    private int selected;
    private int pulledTo;
    private float pulled;

    Segments(Context context, Look look, String[] labels, int selected, IntConsumer chosen) {
        super(context);
        this.look = look;
        this.selected = selected;
        this.chosen = chosen;
        pulledTo = selected;
        setWillNotDraw(false);
        for (int i = 0; i < labels.length; i++) {
            addView(segment(labels[i], i), new LayoutParams(0, look.pixels(HEIGHT), 1));
        }
    }

    private Button segment(String label, int index) {
        Button segment = new Button(getContext()) {
            @Override
            public void onInitializeAccessibilityNodeInfo(AccessibilityNodeInfo info) {
                super.onInitializeAccessibilityNodeInfo(info);
                info.setSelected(index == selected);
            }
        };
        segment.setText(label);
        segment.setAllCaps(false);
        segment.setTextSize(14);
        segment.setSingleLine(true);
        segment.setGravity(Gravity.CENTER);
        segment.setPadding(0, 0, 0, 0);
        segment.setBackground(null);
        segment.setStateListAnimator(null);
        segment.setOnClickListener(view -> choose(index));
        return segment;
    }

    @Override
    protected void onDraw(Canvas canvas) {
        float height = getHeight();
        paint.setColor(look.colors.card);
        canvas.drawRoundRect(0, 0, getWidth(), height, height / 2, height / 2, paint);

        float inset = look.pixels(INSET);
        float halfWidth = getChildAt(selected).getWidth() / 2f - inset;
        float radius = height / 2 - inset;
        if (water == null) {
            water = new Water(halfWidth);
        }
        if (pulledTo == selected) {
            water.flowTo(middle(selected));
        } else {
            water.lean(middle(selected), middle(pulledTo), pulled);
        }
        water.advance(this);
        // As much longer as it is thinner, whatever its width is.
        float extra = radius * water.stretch() * 0.5f;
        float frontWidth = (halfWidth + extra) * water.frontSize();
        float backWidth = (halfWidth + extra) * water.backSize();
        shape.rewind();
        Fluid.addMarks(shape, height / 2, water.front(), frontWidth, (radius - extra) * water.frontSize(),
                water.back(), backWidth, (radius - extra) * water.backSize(), Water.REACH);
        paint.setColor(look.colors.ink);
        canvas.drawPath(shape, paint);
        for (int i = 0; i < getChildCount(); i++) {
            Button segment = (Button) getChildAt(i);
            float inside = Math.max(
                    covers(water.front(), frontWidth, segment, halfWidth) * water.frontSize(),
                    covers(water.back(), backWidth, segment, halfWidth) * water.backSize());
            segment.setTextColor(Look.blend(look.colors.muted, look.colors.onInk, inside));
        }
    }

    private float middle(int index) {
        View segment = getChildAt(index);
        return segment.getLeft() + segment.getWidth() / 2f;
    }

    /** How much of a segment a mark covers, from 0 to 1. */
    private static float covers(float mark, float markWidth, View segment, float halfWidth) {
        float shared = Math.min(mark + markWidth, segment.getRight()) - Math.max(mark - markWidth, segment.getLeft());
        return Math.max(0, Math.min(1, shared / (2 * halfWidth)));
    }

    /** Whether there is a choice next to the selected one: 1 is after it, -1 before it. */
    boolean hasNext(int step) {
        return selected + step >= 0 && selected + step < getChildCount();
    }

    void chooseNext(int step) {
        choose(selected + step);
    }

    /** Lets the mark follow a finger towards the next choice: 0 is not at all, 1 is all the way. */
    void lean(int step, float part) {
        pulledTo = selected + step;
        pulled = part;
        invalidate();
    }

    void letGo() {
        pulledTo = selected;
        invalidate();
    }

    private void choose(int index) {
        if (selected != index) {
            selected = index;
            pulledTo = index;
            invalidate();
            chosen.accept(index);
        }
    }
}
