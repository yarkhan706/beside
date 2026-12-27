package app.beside.phone;

import android.animation.ValueAnimator;
import android.transition.ChangeBounds;
import android.transition.Fade;
import android.transition.TransitionManager;
import android.transition.TransitionSet;
import android.util.Property;
import android.view.Choreographer;
import android.view.View;
import android.view.ViewGroup;
import android.view.animation.PathInterpolator;
import android.widget.TextView;
import java.util.HashMap;
import java.util.Map;

/**
 * Movements that say where something came from. A new movement takes over from the one before it, with its speed.
 * Without animations in Android's settings, everything is in its place at once.
 */
final class Motion {
    private static final PathInterpolator SETTLE = new PathInterpolator(0.2f, 0, 0, 1);
    private static final int PAGE_DISTANCE = 30;
    /** Every next part of a page starts this much further away, so that they follow each other. */
    private static final int PART_DISTANCE = 12;
    private static final int MOST_PARTS = 7;
    private static final int LEAVE_MILLIS = 90;
    private static final int COME_MILLIS = 180;
    private static final int REARRANGE_MILLIS = 280;

    /** Only what is moving now. */
    private static final Map<Moving, Mover> MOVERS = new HashMap<>();

    private Motion() {}

    private record Moving(View view, Property<View, Float> property) {}

    private static final class Mover implements Choreographer.FrameCallback {
        private final Moving moving;
        private final Spring spring = new Spring(null);
        private float target;
        private Spring.Pace pace;
        private Runnable then;
        private long lastFrame;

        Mover(Moving moving) {
            this.moving = moving;
            spring.value = moving.property.get(moving.view);
        }

        @Override
        public void doFrame(long nanos) {
            if (MOVERS.get(moving) != this) {
                return;
            }
            spring.step(target, pace, lastFrame == 0 ? 1 / 120f : (nanos - lastFrame) / 1e9f);
            lastFrame = nanos;
            boolean inPixels = moving.property == View.TRANSLATION_X || moving.property == View.TRANSLATION_Y;
            if (spring.isStill(target, inPixels ? 0.3f : 0.002f) || !moving.view.isAttachedToWindow()) {
                finish(moving, target, then);
            } else {
                moving.property.set(moving.view, spring.value);
                Choreographer.getInstance().postFrameCallback(this);
            }
        }
    }

    static void move(View view, Property<View, Float> property, float target, Spring.Pace pace) {
        move(view, property, target, pace, 0, null);
    }

    /** Takes the speed of a finger that let go, in pixels per second, or 0 to keep the speed it has. */
    static void move(View view, Property<View, Float> property, float target, Spring.Pace pace, float speed, Runnable then) {
        Moving moving = new Moving(view, property);
        if (!ValueAnimator.areAnimatorsEnabled()) {
            finish(moving, target, then);
            return;
        }
        Mover mover = MOVERS.get(moving);
        if (mover == null) {
            mover = new Mover(moving);
            MOVERS.put(moving, mover);
            Choreographer.getInstance().postFrameCallback(mover);
        }
        if (speed != 0) {
            mover.spring.speed = speed;
        }
        mover.target = target;
        mover.pace = pace;
        mover.then = then;
    }

    private static void finish(Moving moving, float target, Runnable then) {
        MOVERS.remove(moving);
        moving.property.set(moving.view, target);
        if (then != null) {
            then.run();
        }
    }

    /** Puts it there without moving, for a finger that holds it or for where a movement starts. */
    static void put(View view, Property<View, Float> property, float value) {
        MOVERS.remove(new Moving(view, property));
        property.set(view, value);
    }

    /** One view leaves while another glides in from the side: 1 for the right, -1 for the left. They lie on each other. */
    static void swap(View old, View shown, int from, Look look) {
        int distance = from * look.pixels(PAGE_DISTANCE);
        move(old, View.TRANSLATION_X, -distance / 2f, Spring.Pace.QUICK);
        move(old, View.ALPHA, 0, Spring.Pace.FADE, 0, () -> old.setVisibility(View.GONE));
        if (shown.getVisibility() != View.VISIBLE) {
            shown.setVisibility(View.VISIBLE);
            put(shown, View.ALPHA, 0);
            put(shown, View.TRANSLATION_X, distance);
        }
        shown.bringToFront();
        move(shown, View.ALPHA, 1, Spring.Pace.FADE);
        move(shown, View.TRANSLATION_X, 0, Spring.Pace.TRAILING);
        ViewGroup parts = (ViewGroup) shown;
        if (parts.getChildCount() == 1 && parts.getChildAt(0) instanceof ViewGroup page) {
            parts = page;
        }
        for (int i = 1; i < Math.min(parts.getChildCount(), MOST_PARTS); i++) {
            View part = parts.getChildAt(i);
            put(part, View.TRANSLATION_X, from * i * look.pixels(PART_DISTANCE));
            move(part, View.TRANSLATION_X, 0, Spring.Pace.TRAILING);
        }
    }

    /** Glides a title in from the same side as its page. */
    static void retitle(TextView title, String text, int from, Look look) {
        title.setText(text);
        put(title, View.ALPHA, 0);
        put(title, View.TRANSLATION_X, from * look.pixels(PAGE_DISTANCE) / 2f);
        move(title, View.ALPHA, 1, Spring.Pace.FADE);
        move(title, View.TRANSLATION_X, 0, Spring.Pace.TRAILING);
    }

    /** Changes a text by fading. Saying the same again does nothing. */
    static void say(TextView view, String text) {
        if (text.equals(view.getTag())) {
            return;
        }
        view.setTag(text);
        if (!view.isShown() || view.length() == 0) {
            view.setText(text);
            return;
        }
        move(view, View.ALPHA, 0, Spring.Pace.FADE, 0, () -> {
            view.setText(text);
            move(view, View.ALPHA, 1, Spring.Pace.FADE);
        });
    }

    /** Call before adding, hiding or removing views, so that the ones around them glide to their new places. */
    static void rearrange(ViewGroup scene) {
        if (scene.isShown() && scene.isLaidOut()) {
            TransitionManager.beginDelayedTransition(scene, new TransitionSet()
                    .addTransition(new Fade(Fade.OUT).setDuration(LEAVE_MILLIS))
                    .addTransition(new ChangeBounds().setDuration(REARRANGE_MILLIS).setInterpolator(SETTLE))
                    .addTransition(new Fade(Fade.IN).setDuration(COME_MILLIS)));
        }
    }
}
