package app.beside.phone;

import android.graphics.Path;

/** Draws drops that flow into each other. windows/src/fluid.rs has the same shapes. */
final class Fluid {
    private static final double QUARTER = Math.PI / 2;

    private Fluid() {}

    static void addDrop(Path path, float x, float y, float radius) {
        if (radius > 0) {
            path.addCircle(x, y, radius, Path.Direction.CW);
        }
    }

    /**
     * Adds two drops, joined while they are close.
     *
     * @param reach how far they stretch, in sums of their radii
     */
    static void addPair(Path path, float ax, float ay, float ar, float bx, float by, float br, float reach) {
        addDrop(path, ax, ay, ar);
        addDrop(path, bx, by, br);
        addNeck(path, ax, ay, ar, bx, by, br, reach);
    }

    /** Two marks on one line with round ends, joined while they are close. Each has half its width and its height. */
    static void addMarks(Path path, float y, float ax, float aWidth, float ar, float bx, float bWidth, float br, float reach) {
        path.addRoundRect(ax - aWidth, y - ar, ax + aWidth, y + ar, ar, ar, Path.Direction.CW);
        path.addRoundRect(bx - bWidth, y - br, bx + bWidth, y + br, br, br, Path.Direction.CW);
        float side = Math.signum(ax - bx);
        // The round ends that face each other.
        float aEnd = ax - side * (aWidth - ar);
        float bEnd = bx + side * (bWidth - br);
        if ((aEnd - bEnd) * side > 0) {
            addNeck(path, aEnd, y, ar, bEnd, y, br, reach);
        }
    }

    private static void addNeck(Path path, float ax, float ay, float ar, float bx, float by, float br, float reach) {
        double distance = Math.hypot(bx - ax, by - ay);
        double both = ar + br;
        double limit = both * reach;
        if (ar <= 0 || br <= 0 || distance >= limit || distance <= Math.abs(ar - br) + 0.01) {
            return;
        }
        // While the drops overlap, the neck starts where their outlines cross.
        double crossA = distance < both ? crossing(ar, br, distance) : 0;
        double crossB = distance < both ? crossing(br, ar, distance) : 0;
        double width = 0.5 * Math.min(1, (limit - distance) / (limit * 0.3));
        double toward = Math.atan2(by - ay, bx - ax);
        double tangent = Math.acos((ar - br) / distance);
        double fromA = crossA + (tangent - crossA) * width;
        double fromB = Math.PI - crossB - (Math.PI - crossB - tangent) * width;

        double leftA = toward + fromA;
        double rightA = toward - fromA;
        double leftB = toward + fromB;
        double rightB = toward - fromB;
        double startX = ax + Math.cos(leftA) * ar;
        double startY = ay + Math.sin(leftA) * ar;
        double endX = bx + Math.cos(leftB) * br;
        double endY = by + Math.sin(leftB) * br;
        double pull = Math.min(width * 2.4, Math.hypot(endX - startX, endY - startY) / both) * Math.min(1, distance * 2 / both);

        // Clockwise like the drops, or the places where they overlap would be empty.
        double topX = ax + Math.cos(rightA) * ar;
        double topY = ay + Math.sin(rightA) * ar;
        double farX = bx + Math.cos(rightB) * br;
        double farY = by + Math.sin(rightB) * br;
        path.moveTo((float) topX, (float) topY);
        curve(path, topX, topY, rightA + QUARTER, ar * pull, farX, farY, rightB - QUARTER, br * pull);
        path.lineTo((float) endX, (float) endY);
        curve(path, endX, endY, leftB + QUARTER, br * pull, startX, startY, leftA - QUARTER, ar * pull);
        path.close();
    }

    private static double crossing(double near, double far, double distance) {
        return Math.acos(Math.max(-1, Math.min(1, (near * near + distance * distance - far * far) / (2 * near * distance))));
    }

    private static void curve(Path path, double x, double y, double leave, double leavePull,
            double endX, double endY, double arrive, double arrivePull) {
        path.cubicTo(
                (float) (x + Math.cos(leave) * leavePull), (float) (y + Math.sin(leave) * leavePull),
                (float) (endX + Math.cos(arrive) * arrivePull), (float) (endY + Math.sin(arrive) * arrivePull),
                (float) endX, (float) endY);
    }
}
