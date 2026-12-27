package app.beside.phone;

/** Decides what a finger that moves sideways means. */
final class Swipe {
    /** How much further sideways than up or down a finger must go. */
    private static final float SIDEWAYS = 1.5f;
    private static final float FAR_ENOUGH = 0.4f;
    private static final float FAST_DP_PER_SECOND = 450;

    private Swipe() {}

    static boolean isSideways(float x, float y, float slop) {
        return Math.abs(x) > slop && Math.abs(x) > Math.abs(y) * SIDEWAYS;
    }

    /**
     * Whether it goes on to the next page when the finger lets go.
     *
     * @param part how far the page was pulled, from 0 to 1
     * @param speed towards the next page in dp per second, and less than 0 on its way back
     */
    static boolean goesOn(float part, float speed) {
        return Math.abs(speed) > FAST_DP_PER_SECOND ? speed > 0 : part > FAR_ENOUGH;
    }
}
