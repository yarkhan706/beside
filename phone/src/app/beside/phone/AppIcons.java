package app.beside.phone;

import android.content.Context;
import android.content.Intent;
import android.content.pm.PackageManager;
import android.content.pm.ResolveInfo;
import android.graphics.Bitmap;
import android.graphics.Canvas;
import android.graphics.drawable.Drawable;
import java.io.ByteArrayOutputStream;
import java.io.DataOutputStream;
import java.io.IOException;
import java.util.List;
import java.util.TreeSet;

/** The phone's apps and their icons. */
final class AppIcons {
    private static final int PIXELS = 96;

    private AppIcons() {}

    static List<ResolveInfo> launchableApps(PackageManager packages) {
        Intent launchable = new Intent(Intent.ACTION_MAIN).addCategory(Intent.CATEGORY_LAUNCHER);
        return packages.queryIntentActivities(launchable, 0);
    }

    static byte[] png(PackageManager packages, String packageName) throws PackageManager.NameNotFoundException {
        Drawable icon = packages.getApplicationIcon(packageName);
        Bitmap bitmap = Bitmap.createBitmap(PIXELS, PIXELS, Bitmap.Config.ARGB_8888);
        icon.setBounds(0, 0, PIXELS, PIXELS);
        icon.draw(new Canvas(bitmap));
        ByteArrayOutputStream png = new ByteArrayOutputStream();
        bitmap.compress(Bitmap.CompressFormat.PNG, 100, png);
        return png.toByteArray();
    }

    /** Sends each app's package name, icon size and icon. An empty name marks the end. */
    static void sendAll(Context context, DataOutputStream out) throws IOException {
        PackageManager packages = context.getPackageManager();
        TreeSet<String> names = new TreeSet<>();
        for (ResolveInfo app : launchableApps(packages)) {
            names.add(app.activityInfo.packageName);
        }
        for (String name : names) {
            try {
                byte[] png = png(packages, name);
                out.writeUTF(name);
                out.writeInt(png.length);
                out.write(png);
            } catch (PackageManager.NameNotFoundException justUninstalled) {
                // The PC shows a letter for apps without an icon.
            }
        }
        out.writeUTF("");
        out.flush();
    }
}
