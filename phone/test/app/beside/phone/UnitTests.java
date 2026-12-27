package app.beside.phone;

import android.view.Display;

/** Checks how things move, without a phone. Run it with phone/test.ps1. */
public final class UnitTests {
    private static final float SIZE = 22;
    /** From one tab to the next. */
    private static final float DISTANCE = 95;

    public static void main(String[] arguments) {
        becomesTwoDropsAndThenOne();
        losesNoWater();
        comesBackWhenAFingerLetsItGo();
        doesNotJumpWhenTheTargetChanges();
        settles();
        swipes();
        knowsWhenThePhoneIsUsed();
        knowsCalls();
        System.out.println("All phone unit tests passed");
    }

    private static Water flowing(int milliseconds) {
        Water water = new Water(SIZE);
        water.flowTo(0);
        water.flowTo(DISTANCE);
        run(water, milliseconds);
        return water;
    }

    private static void run(Water water, int milliseconds) {
        for (int i = 0; i < milliseconds; i++) {
            water.step(0.001f);
        }
    }

    private static void becomesTwoDropsAndThenOne() {
        Water start = flowing(0);
        check(start.front() == 0 && start.backSize() == 1 && start.frontSize() == 0, "starts as one drop");
        boolean apart = false;
        for (int time = 0; time < 400; time++) {
            Water water = flowing(time);
            apart |= Math.abs(water.front() - water.back()) > SIZE * (water.frontSize() + water.backSize()) + 4;
        }
        check(apart, "becomes two drops");
        Water end = flowing(900);
        check(Math.abs(end.front() - DISTANCE) < 0.1f && end.frontSize() > 0.99f && end.backSize() < 0.1f, "ends as one drop");
    }

    private static void losesNoWater() {
        for (int time = 0; time < 400; time++) {
            Water water = flowing(time);
            double amount = Math.pow(water.frontSize(), 2) + Math.pow(water.backSize(), 2);
            boolean apart = Math.abs(water.front() - water.back()) > SIZE / 2;
            check(amount > 0.99 && (!apart || amount < 1.01), "keeps its water, but had " + amount + " after " + time + " ms");
        }
    }

    private static void comesBackWhenAFingerLetsItGo() {
        Water water = new Water(SIZE);
        water.flowTo(0);
        water.lean(0, DISTANCE, 0.5f);
        run(water, 600);
        check(water.back() == 0 && water.front() > DISTANCE * 0.4f, "follows the finger while the rest stays");
        check(water.isStill(), "is still under a finger that is still");
        water.flowTo(0);
        run(water, 900);
        check(Math.abs(water.front()) < 0.1f && water.frontSize() > 0.99f, "comes back whole");
    }

    private static void doesNotJumpWhenTheTargetChanges() {
        Water water = flowing(90);
        float front = water.front();
        float size = water.frontSize();
        water.flowTo(DISTANCE * 3);
        check(water.front() == front && water.frontSize() == size, "goes on from where it is");
    }

    private static void settles() {
        check(flowing(1500).isStill(), "stops drawing in the end");
    }

    private static void swipes() {
        check(Swipe.isSideways(30, 10, 20) && !Swipe.isSideways(30, 25, 20) && !Swipe.isSideways(10, 0, 20), "tells swiping from scrolling");
        check(Swipe.goesOn(0.5f, 0) && !Swipe.goesOn(0.2f, 0), "needs to go far enough");
        check(Swipe.goesOn(0.1f, 900) && !Swipe.goesOn(0.8f, -900), "follows a fast finger");
    }

    private static void knowsWhenThePhoneIsUsed() {
        check(PhoneUse.isInUse(Display.STATE_ON, false), "is in use when unlocked and on");
        check(!PhoneUse.isInUse(Display.STATE_ON, true), "is not in use on the lock screen");
        check(!PhoneUse.isInUse(Display.STATE_OFF, false) && !PhoneUse.isInUse(Display.STATE_DOZE, false), "is not in use when dark");
    }

    private static void knowsCalls() {
        check(Calls.state(1, false, false, true) == Calls.State.RINGING, "a call marked as incoming rings");
        check(Calls.state(2, false, true, true) == Calls.State.ACTIVE, "a call marked as ongoing is active, even if it fills the screen");
        check(Calls.state(0, true, false, true) == Calls.State.RINGING, "what can be answered rings");
        check(Calls.state(0, false, false, true) == Calls.State.ACTIVE, "what goes on without an answer button is active");
        check(Calls.state(0, false, false, false) == Calls.State.NONE, "what is left behind is no call");
        check(Calls.saysAnswer("ANSWER") && Calls.saysAnswer("Accept call") && !Calls.saysAnswer("Decline"), "reads the buttons");
    }

    private static void check(boolean isTrue, String expected) {
        if (!isTrue) {
            throw new AssertionError("Expected: " + expected);
        }
    }
}
