package app.beside.phone;

import android.content.Context;
import android.view.HapticFeedbackConstants;
import android.view.MotionEvent;
import android.view.VelocityTracker;
import android.view.View;
import android.view.ViewConfiguration;
import android.widget.FrameLayout;
import java.util.ArrayList;
import java.util.List;

/**
 * The pages behind the tabs. They follow a finger that moves sideways. A page with choices of its own goes through
 * those first, and then on to the next tab.
 */
final class Pager extends FrameLayout {
    interface Changed {
        /** @param from the side the new page comes from: 1 for the right, -1 for the left */
        void to(int index, int from);
    }

    /** A page's own choices, and what they change. Null for a page without them. */
    record Choice(Segments segments, View content) {}

    private static final int RESISTANCE = 5;
    private static final int CONTENT_RESISTANCE = 3;

    private final Look look;
    private final Changed changed;
    private final float slop;
    private final List<View> pages = new ArrayList<>();
    private final List<Choice> choices = new ArrayList<>();
    private final VelocityTracker finger = VelocityTracker.obtain();
    private TabBar tabs;
    private int shown;
    private float downX;
    private float downY;
    private boolean dragging;
    /** Where the finger goes: 1 is on to the page at the right. */
    private int direction;
    /** Where the page was when the finger took it. */
    private float takenAt;

    Pager(Context context, Look look, int shown, Changed changed) {
        super(context);
        this.look = look;
        this.shown = shown;
        this.changed = changed;
        slop = ViewConfiguration.get(context).getScaledTouchSlop();
    }

    void follow(TabBar tabs) {
        this.tabs = tabs;
    }

    void addPage(View page, Choice choice) {
        page.setVisibility(pages.size() == shown ? VISIBLE : GONE);
        pages.add(page);
        choices.add(choice);
        addView(page);
    }

    /** For a tab that was touched. */
    void show(int index) {
        int from = index > shown ? 1 : -1;
        Motion.swap(pages.get(shown), pages.get(index), from, look);
        changeTo(index, from);
    }

    private void changeTo(int index, int from) {
        shown = index;
        tabs.show(index);
        changed.to(index, from);
    }

    @Override
    public boolean onInterceptTouchEvent(MotionEvent event) {
        track(event);
        if (event.getActionMasked() == MotionEvent.ACTION_DOWN) {
            downX = event.getX();
            downY = event.getY();
            dragging = false;
        } else if (event.getActionMasked() == MotionEvent.ACTION_MOVE) {
            return startsDragging(event);
        }
        return false;
    }

    @Override
    public boolean onTouchEvent(MotionEvent event) {
        track(event);
        switch (event.getActionMasked()) {
            case MotionEvent.ACTION_MOVE:
                if (startsDragging(event)) {
                    drag(event.getX() - downX);
                }
                break;
            case MotionEvent.ACTION_UP:
            case MotionEvent.ACTION_CANCEL:
                if (dragging) {
                    finger.computeCurrentVelocity(1000);
                    letGo(event.getX() - downX, finger.getXVelocity(), event.getActionMasked() == MotionEvent.ACTION_UP);
                }
                break;
            default:
                break;
        }
        return true;
    }

    private void track(MotionEvent event) {
        if (event.getActionMasked() == MotionEvent.ACTION_DOWN) {
            finger.clear();
        }
        finger.addMovement(event);
    }

    private boolean startsDragging(MotionEvent event) {
        float x = event.getX() - downX;
        if (dragging || !Swipe.isSideways(x, event.getY() - downY, slop)) {
            return dragging;
        }
        dragging = true;
        direction = x < 0 ? 1 : -1;
        // From here on, so that the page does not jump under the finger.
        downX = event.getX();
        takenAt = pages.get(shown).getTranslationX();
        getParent().requestDisallowInterceptTouchEvent(true);
        return true;
    }

    private boolean staysOnPage() {
        Choice choice = choices.get(shown);
        return choice != null && choice.segments.hasNext(direction);
    }

    private View nextPage() {
        int next = shown + direction;
        return next >= 0 && next < pages.size() ? pages.get(next) : null;
    }

    /** How far on its way the finger is, from 0 to 1. A choice needs less than a whole page. */
    private float part(float x) {
        float whole = staysOnPage() ? getWidth() / 2f : getWidth();
        return Math.max(0, Math.min(1, -direction * x / whole));
    }

    private void drag(float x) {
        float part = part(x);
        if (staysOnPage()) {
            Choice choice = choices.get(shown);
            choice.segments.lean(direction, part);
            Motion.put(choice.content, View.TRANSLATION_X, -direction * part * getWidth() / 2 / CONTENT_RESISTANCE);
            return;
        }
        View page = pages.get(shown);
        View next = nextPage();
        if (next == null) {
            Motion.put(page, View.TRANSLATION_X, takenAt - direction * part * getWidth() / RESISTANCE);
            return;
        }
        float moved = takenAt - direction * part * getWidth();
        Motion.put(page, View.ALPHA, 1);
        Motion.put(page, View.TRANSLATION_X, moved);
        next.setVisibility(VISIBLE);
        Motion.put(next, View.ALPHA, 1);
        Motion.put(next, View.TRANSLATION_X, moved + direction * getWidth());
        tabs.lean(shown + direction, part);
    }

    private void letGo(float x, float speed, boolean finished) {
        dragging = false;
        float density = getResources().getDisplayMetrics().density;
        boolean goesOn = finished && Swipe.goesOn(part(x), -direction * speed / density);
        if (staysOnPage()) {
            Choice choice = choices.get(shown);
            Motion.move(choice.content, View.TRANSLATION_X, 0, Spring.Pace.TRAILING);
            if (goesOn) {
                performHapticFeedback(HapticFeedbackConstants.CLOCK_TICK);
                choice.segments.chooseNext(direction);
            } else {
                choice.segments.letGo();
            }
            return;
        }
        View page = pages.get(shown);
        View next = nextPage();
        if (next == null) {
            Motion.move(page, View.TRANSLATION_X, 0, Spring.Pace.TRAILING);
        } else if (goesOn) {
            performHapticFeedback(HapticFeedbackConstants.CLOCK_TICK);
            Motion.move(page, View.TRANSLATION_X, -direction * getWidth(), Spring.Pace.TRAILING, speed, () -> page.setVisibility(GONE));
            Motion.move(next, View.TRANSLATION_X, 0, Spring.Pace.TRAILING, speed, null);
            changeTo(shown + direction, direction);
        } else {
            Motion.move(page, View.TRANSLATION_X, 0, Spring.Pace.TRAILING, speed, null);
            Motion.move(next, View.TRANSLATION_X, direction * getWidth(), Spring.Pace.TRAILING, speed, () -> next.setVisibility(GONE));
            tabs.show(shown);
        }
    }
}
