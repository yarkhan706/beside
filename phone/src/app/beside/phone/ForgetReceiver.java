package app.beside.phone;

import android.content.BroadcastReceiver;
import android.content.Context;
import android.content.Intent;

/**
 * The PC tells this phone to forget it. Android starts Beside for this if needed, and the manifest
 * lets only adb send it. The result tells the PC that it worked.
 */
public final class ForgetReceiver extends BroadcastReceiver {
    private static final int FORGOTTEN = 1;

    @Override
    public void onReceive(Context context, Intent order) {
        PcLink.INSTANCE.start(context);
        PcLink.INSTANCE.forgottenByPc();
        setResultCode(FORGOTTEN);
    }
}
