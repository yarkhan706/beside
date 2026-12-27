package app.beside.phone;

import android.animation.ValueAnimator;
import android.content.Context;
import android.graphics.Canvas;
import android.graphics.Paint;
import android.graphics.Path;
import android.view.View;

/** A line that fills up behind a drop. While the end is unknown, the drop wanders. */
final class ProgressDrop extends View {
    private static final int UNKNOWN = -1;

    private final Look look;
    private final Paint paint = new Paint(Paint.ANTI_ALIAS_FLAG);
    private final Path shape = new Path();
    private final Spring front = new Spring(this);
    private float done = UNKNOWN;

    ProgressDrop(Context context, Look look) {
        super(context);
        this.look = look;
        setImportantForAccessibility(IMPORTANT_FOR_ACCESSIBILITY_NO);
    }

    /** Takes a part from 0 to 1, or less than 0 when it is unknown. */
    void show(float part) {
        if (done != part) {
            done = part;
            invalidate();
        }
    }

    @Override
    protected void onMeasure(int width, int height) {
        setMeasuredDimension(MeasureSpec.getSize(width), look.pixels(16));
    }

    @Override
    protected void onDraw(Canvas canvas) {
        float drop = look.pixels(6);
        float length = getWidth() - 2 * drop;
        float y = getHeight() / 2f;
        paint.setStrokeWidth(look.pixels(4));
        paint.setStrokeCap(Paint.Cap.ROUND);
        paint.setColor(look.colors.raised);
        canvas.drawLine(drop, y, drop + length, y, paint);
        paint.setColor(look.colors.ink);
        float ahead;
        float behind;
        if (done >= 0) {
            ahead = drop + length * Math.max(0, Math.min(1, front.follow(done, Spring.Pace.TRAILING)));
            behind = Math.max(drop, ahead - look.pixels(11));
            canvas.drawLine(drop, y, ahead, y, paint);
        } else {
            double time = ValueAnimator.areAnimatorsEnabled() ? getDrawingTime() / 1000.0 * 1.8 : 0;
            ahead = drop + length * wander(time);
            behind = drop + length * wander(time - 0.12);
            if (time != 0) {
                postInvalidateOnAnimation();
            }
        }
        shape.rewind();
        Fluid.addPair(shape, ahead, y, drop, behind, y, drop / 2, 2.6f);
        canvas.drawPath(shape, paint);
    }

    private static float wander(double time) {
        return (float) (0.5 - 0.5 * Math.cos(time));
    }
}
