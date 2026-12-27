package app.beside.phone;

import android.animation.ValueAnimator;
import android.content.Context;
import android.graphics.Canvas;
import android.graphics.Paint;
import android.graphics.Path;
import android.graphics.Typeface;
import android.text.TextPaint;
import android.text.TextUtils;
import android.view.View;

/** The phone and the PC as two drops. They join when connected, and files travel between them. */
final class ConnectionView extends View {
    /** Sizes for a view of this height, in dp. Other heights scale them. */
    private static final float DESIGN_HEIGHT = 120;
    private static final float PHONE_DROP = 34;
    private static final float PC_DROP = 50;
    private static final float CONNECTED = 122;
    private static final float APART = 168;
    private static final int LABEL_HEIGHT = 26;
    private static final int LABEL_SP = 13;
    private static final float TRAVELS_PER_SECOND = 0.8f;

    private final Look look;
    private final int height;
    private final Paint fill = new Paint(Paint.ANTI_ALIAS_FLAG);
    private final Paint outline = new Paint(Paint.ANTI_ALIAS_FLAG);
    private final Path shape = new Path();
    private final Spring distance = new Spring(this);
    private final Spring strength = new Spring(this);
    private boolean connected;
    private boolean sending;
    private final TextPaint label = new TextPaint(Paint.ANTI_ALIAS_FLAG);
    private String phoneName = "";
    private String pcName = "";

    ConnectionView(Context context, Look look, int height) {
        super(context);
        this.look = look;
        this.height = height;
        outline.setStyle(Paint.Style.STROKE);
        outline.setStrokeCap(Paint.Cap.ROUND);
        outline.setStrokeJoin(Paint.Join.ROUND);
        outline.setColor(look.colors.onInk);
        label.setColor(look.colors.ink);
        label.setTextAlign(Paint.Align.CENTER);
        label.setTypeface(Typeface.create("sans-serif-medium", Typeface.NORMAL));
        label.setTextSize(LABEL_SP * getResources().getDisplayMetrics().scaledDensity);
        // The text next to it says the same.
        setImportantForAccessibility(IMPORTANT_FOR_ACCESSIBILITY_NO);
    }

    /** Writes what the two are called under their drops. */
    void name(String phone, String pc) {
        if (!phoneName.equals(phone) || !pcName.equals(pc)) {
            phoneName = phone;
            pcName = pc;
            requestLayout();
            invalidate();
        }
    }

    void show(boolean connected, boolean sending) {
        if (this.connected != connected || this.sending != sending) {
            this.connected = connected;
            this.sending = sending;
            invalidate();
        }
    }

    @Override
    protected void onMeasure(int width, int heightSpec) {
        setMeasuredDimension(MeasureSpec.getSize(width), look.pixels(height) + (phoneName.isEmpty() ? 0 : look.pixels(LABEL_HEIGHT)));
    }

    @Override
    protected void onDraw(Canvas canvas) {
        float unit = look.pixels(height) / DESIGN_HEIGHT;
        float apart = distance.follow(connected ? CONNECTED : APART, Spring.Pace.TRAILING) * unit;
        float shown = strength.follow(connected ? 1 : 0, Spring.Pace.FADE);
        float small = PHONE_DROP * unit;
        float big = PC_DROP * unit;
        float phone = (getWidth() - apart - small - big) / 2 + small;
        float pc = phone + apart;
        float y = look.pixels(height) / 2f;

        shape.rewind();
        Fluid.addPair(shape, phone, y, small, pc, y, big, 1.75f);
        if (sending && connected && ValueAnimator.areAnimatorsEnabled()) {
            float along = getDrawingTime() / 1000f * TRAVELS_PER_SECOND % 1;
            float x = phone + (pc - phone) * along;
            float size = 26 * unit * (float) Math.sin(Math.PI * along);
            Fluid.addPair(shape, phone, y, small, x, y, size, 1.5f);
            Fluid.addPair(shape, x, y, size, pc, y, big, 1.5f);
            postInvalidateOnAnimation();
        }
        fill.setColor(Look.blend(look.colors.muted, look.colors.ink, Math.max(0, Math.min(1, shown))));
        canvas.drawPath(shape, fill);

        outline.setStrokeWidth(2.6f * unit);
        canvas.drawRoundRect(phone - 8 * unit, y - 14 * unit, phone + 8 * unit, y + 14 * unit, 4 * unit, 4 * unit, outline);
        canvas.drawRoundRect(pc - 19 * unit, y - 16 * unit, pc + 19 * unit, y + 9 * unit, 4 * unit, 4 * unit, outline);
        canvas.drawLine(pc - 25 * unit, y + 16 * unit, pc + 25 * unit, y + 16 * unit, outline);
        writeName(canvas, phoneName, phone);
        writeName(canvas, pcName, pc);
    }

    /** Centred under its drop, as far as the edge of the screen allows. */
    private void writeName(Canvas canvas, String name, float x) {
        if (name.isEmpty()) {
            return;
        }
        float room = getWidth() / 2f - look.pixels(8);
        String shown = TextUtils.ellipsize(name, label, room, TextUtils.TruncateAt.END).toString();
        float half = label.measureText(shown) / 2;
        // Each keeps to its own side of the middle between the drops.
        boolean isPhone = x < getWidth() / 2f;
        float middle = isPhone ? Math.min(x, getWidth() / 2f - half - look.pixels(4)) : Math.max(x, getWidth() / 2f + half + look.pixels(4));
        middle = Math.max(half, Math.min(getWidth() - half, middle));
        canvas.drawText(shown, middle, look.pixels(height) + look.pixels(LABEL_HEIGHT) * 0.7f, label);
    }
}
