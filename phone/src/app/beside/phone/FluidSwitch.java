package app.beside.phone;

import android.content.Context;
import android.graphics.Canvas;
import android.graphics.Paint;
import android.graphics.Path;
import android.view.Gravity;
import android.view.HapticFeedbackConstants;
import android.widget.CompoundButton;
import android.widget.Switch;

/** A line of text with a switch at its end, whose drop is pulled from side to side. */
final class FluidSwitch extends CompoundButton {
    private static final int WIDTH = 50;
    private static final int HEIGHT = 30;

    private final Look look;
    private final Paint paint = new Paint(Paint.ANTI_ALIAS_FLAG);
    private final Path shape = new Path();
    private final Spring front = new Spring(this);
    private final Spring back = new Spring(this);
    private final Spring strength = new Spring(this);
    private final Spring swelling = new Spring(this);

    FluidSwitch(Context context, Look look) {
        super(context);
        this.look = look;
        setGravity(Gravity.CENTER_VERTICAL);
        setMinHeight(look.pixels(56));
        setPadding(0, 0, look.pixels(WIDTH + 14), 0);
        setClickable(true);
        setFocusable(true);
    }

    /** Android redraws only its own switch pictures by itself. */
    @Override
    public void setChecked(boolean checked) {
        super.setChecked(checked);
        invalidate();
    }

    @Override
    public boolean performClick() {
        performHapticFeedback(HapticFeedbackConstants.CLOCK_TICK);
        return super.performClick();
    }

    @Override
    public CharSequence getAccessibilityClassName() {
        return Switch.class.getName();
    }

    @Override
    protected void onDraw(Canvas canvas) {
        super.onDraw(canvas);
        float target = isChecked() ? 1 : 0;
        float ahead = front.follow(target, Spring.Pace.QUICK);
        float behind = back.follow(target, Spring.Pace.TRAILING);
        float on = Math.max(0, Math.min(1, strength.follow(target, Spring.Pace.FADE)));

        float width = look.pixels(WIDTH);
        float height = look.pixels(HEIGHT);
        float start = getWidth() - width;
        float top = (getHeight() - height) / 2;
        paint.setColor(Look.blend(look.colors.raised, look.colors.ink, on));
        canvas.drawRoundRect(start, top, getWidth(), top + height, height / 2, height / 2, paint);

        float travel = width - height;
        float first = start + height / 2;
        float size = look.pixels(8) + look.pixels(3) * on + look.pixels(2) * swelling.follow(isPressed() ? 1 : 0, Spring.Pace.QUICK);
        float tail = size - Math.abs(ahead - behind) * travel * 0.25f;
        float y = top + height / 2;
        shape.rewind();
        Fluid.addPair(shape, first + travel * ahead, y, size, first + travel * behind, y, tail, 2.4f);
        paint.setColor(Look.blend(look.colors.muted, look.colors.onInk, on));
        canvas.drawPath(shape, paint);
    }
}
