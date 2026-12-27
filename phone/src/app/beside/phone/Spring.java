package app.beside.phone;

import android.animation.ValueAnimator;
import android.view.View;

/** A value that settles on its target with hardly any bounce. windows/src/motion.rs moves the same way. */
final class Spring {
    /** How a spring moves. */
    enum Pace {
        /** The front of a flowing shape, and what answers a touch. */
        QUICK(560, 0.86f),
        /** The part that is pulled along behind it, and larger things. */
        TRAILING(210, 0.88f),
        /** Colours and see-through things. These must never bounce. */
        FADE(900, 0.99f),
        /** Water that has just landed. The only one that is meant to swing. */
        WOBBLE(640, 0.34f);

        final double pull;
        /** 1 does not bounce at all. */
        final double brake;

        Pace(double pull, double brake) {
            this.pull = pull;
            this.brake = brake;
        }
    }

    /** After a longer pause a spring continues from here instead of jumping ahead. */
    private static final float LONGEST_STEP = 0.1f;
    private static final float STILL = 0.002f;

    /** Null when something else moves the spring with step. */
    private final View view;
    float value;
    float speed;
    private long lastDrawn;
    private boolean started;

    Spring(View view) {
        this.view = view;
    }

    /** Call while drawing. It redraws the view until it is there. The first target is used as it is. */
    float follow(float target, Pace pace) {
        long time = view.getDrawingTime();
        // Relative to the target, because springs move both pixels and fractions.
        if (!started || isStill(target, STILL * Math.max(1, Math.abs(target))) || !ValueAnimator.areAnimatorsEnabled()) {
            started = true;
            value = target;
            speed = 0;
            lastDrawn = 0;
            return value;
        }
        step(target, pace, lastDrawn == 0 ? 1 / 60f : (time - lastDrawn) / 1000f);
        lastDrawn = time;
        view.postInvalidateOnAnimation();
        return value;
    }

    boolean isStill(float target, float still) {
        return Math.abs(value - target) < still && Math.abs(speed) < still * 10;
    }

    /** The exact movement of a spring, so it looks the same at every frame rate. */
    void step(float target, Pace pace, float seconds) {
        double time = Math.min(LONGEST_STEP, seconds);
        double rate = Math.sqrt(pace.pull);
        double swing = rate * Math.sqrt(1 - pace.brake * pace.brake);
        double away = value - target;
        double calmed = Math.exp(-pace.brake * rate * time);
        double sin = Math.sin(swing * time);
        double cos = Math.cos(swing * time);
        value = (float) (target + calmed * (away * cos + (speed + pace.brake * rate * away) / swing * sin));
        speed = (float) (calmed * (speed * cos - (pace.pull * away + pace.brake * rate * speed) / swing * sin));
    }
}
