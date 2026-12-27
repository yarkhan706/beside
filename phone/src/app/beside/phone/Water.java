package app.beside.phone;

import android.animation.ValueAnimator;
import android.view.View;

/**
 * A drop that moves like water: a small drop leaves the big one, pulls a neck behind it until that breaks, and the
 * rest follows and melts into it. Both together always hold the same amount. windows/src/water.rs moves the same way.
 */
final class Water {
    /** How far it stretches before it breaks, in sums of the radii. */
    static final float REACH = 1.55f;
    /** The rest stays where it is until this much of the water has gone ahead. */
    private static final float HOLDS_UNTIL = 0.6f;
    /** A finger that pulls can get this much out of the drop, so that it never lets go of the rest. */
    private static final float MOST_PULLED = 0.5f;
    /** Closer than this, in sizes of the drop, the two still count as one. */
    private static final float TOGETHER = 0.5f;
    private static final float MOST_STRETCH = 0.24f;
    private static final float STILL = 0.005f;

    private final Spring front = new Spring(null);
    private final Spring back = new Spring(null);
    /** How much of the water is in the front drop, from 0 to 1. */
    private final Spring share = new Spring(null);
    /** Longer than round while it is pulled. It wobbles once the drops are one again. */
    private final Spring stretch = new Spring(null);
    private final float size;
    private float target;
    private float shareTarget = 1;
    private boolean started;
    private long lastDrawn;

    /** @param size the radius of the whole drop, or half the width of a longer mark */
    Water(float size) {
        this.size = size;
    }

    /** Sends the water to a place along its line. The first place is used as it is. */
    void flowTo(float place) {
        aim(place, 1);
    }

    /** Lets a finger pull some of it from its place towards another one: 0 is not at all, 1 is all the way. */
    void lean(float place, float other, float part) {
        aim(place + (other - place) * part, MOST_PULLED * part);
    }

    private void aim(float newTarget, float newShare) {
        if (!started) {
            started = true;
            rest(newTarget);
        }
        boolean isOne = shareTarget == 1 && share.value > 0.98f && gap() < 0.1f;
        if (isOne && Math.abs(newTarget - target) > STILL) {
            back.value = front.value;
            back.speed = front.speed;
            share.value = 0;
            share.speed = 0;
        }
        target = newTarget;
        shareTarget = newShare;
    }

    private void rest(float place) {
        target = place;
        shareTarget = 1;
        put(front, place);
        put(back, place);
        put(share, 1);
        put(stretch, 0);
    }

    private static void put(Spring spring, float value) {
        spring.value = value;
        spring.speed = 0;
    }

    /** Call while drawing. It redraws the view until everything is still. */
    void advance(View view) {
        long time = view.getDrawingTime();
        if (!ValueAnimator.areAnimatorsEnabled() && shareTarget == 1) {
            rest(target);
        }
        if (isStill()) {
            lastDrawn = 0;
            return;
        }
        step(lastDrawn == 0 ? 1 / 60f : (time - lastDrawn) / 1000f);
        lastDrawn = time;
        view.postInvalidateOnAnimation();
    }

    boolean isStill() {
        float still = 0.01f * size;
        boolean backIsThere = shareTarget < 1 || back.isStill(target, still);
        return front.isStill(target, still) && backIsThere && share.isStill(shareTarget, STILL) && stretch.isStill(stretchTarget(), STILL);
    }

    void step(float seconds) {
        front.step(target, Spring.Pace.QUICK, seconds);
        share.step(shareTarget, Spring.Pace.TRAILING, seconds);
        if (share.value > HOLDS_UNTIL) {
            back.step(target, Spring.Pace.TRAILING, seconds);
        }
        stretch.step(stretchTarget(), Spring.Pace.WOBBLE, seconds);
    }

    private float stretchTarget() {
        return Math.min(MOST_STRETCH, gap() * 0.2f);
    }

    private float gap() {
        return Math.abs(front.value - back.value) / size;
    }

    float front() {
        return front.value;
    }

    float back() {
        return back.value;
    }

    /** As a part of the whole drop's size, like the ones below. */
    float frontSize() {
        float part = (float) Math.sqrt(sharedPart());
        return part > otherPart() ? together(part) : part;
    }

    float backSize() {
        float part = otherPart();
        return part >= (float) Math.sqrt(sharedPart()) ? together(part) : part;
    }

    float stretch() {
        return Math.max(-MOST_STRETCH, Math.min(MOST_STRETCH, stretch.value));
    }

    private float sharedPart() {
        return Math.max(0, Math.min(1, share.value));
    }

    private float otherPart() {
        return (float) Math.sqrt(1 - sharedPart());
    }

    /** Drops that lie on each other look like one, so the bigger one shows all of the water. */
    private float together(float part) {
        return part + (1 - part) * Math.max(0, 1 - gap() / TOGETHER);
    }
}
