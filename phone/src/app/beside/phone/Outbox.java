package app.beside.phone;

import android.content.Context;
import android.database.Cursor;
import android.net.Uri;
import android.provider.OpenableColumns;
import android.util.Log;
import java.io.IOException;
import java.io.InputStream;
import java.util.HashSet;
import java.util.List;
import java.util.Set;
import org.json.JSONException;

/**
 * Sends files and text to the PC. Each method can take a while, so call them from a background thread.
 */
final class Outbox {
    private static final String NOT_CONNECTED = "Not connected. Open Beside on your PC and try again";
    private static final String DISCONNECTED = "Disconnected. Press Connect in Beside first";

    /** What to tell the user, and the numbers of what is now on its way. */
    static final class Result {
        final String message;
        final Set<Integer> sending;

        private Result(String message, Set<Integer> sending) {
            this.message = message;
            this.sending = sending;
        }
    }

    private Outbox() {}

    static Result sendFiles(Context context, List<Uri> files) {
        if (!PcLink.INSTANCE.awaitConnection()) {
            return new Result(PcLink.INSTANCE.isPaused() ? DISCONNECTED : NOT_CONNECTED, Set.of());
        }
        Set<Integer> sending = new HashSet<>();
        for (Uri file : files) {
            try {
                sending.add(offer(context, file));
            } catch (IOException | JSONException | RuntimeException error) {
                // The app that owns the file can fail in any way; the other files should still go.
                Log.w("Beside", "Could not open a shared file", error);
            }
        }
        int offered = sending.size();
        if (offered < files.size()) {
            return new Result(files.size() == 1 ? "Couldn't open this file" : "Couldn't open " + (files.size() - offered) + " of " + files.size() + " files", sending);
        }
        return new Result(offered == 1 ? "Sending to your PC" : "Sending " + offered + " files to your PC", sending);
    }

    static Result sendText(String text) {
        if (text.isBlank()) {
            return new Result("There is nothing to send", Set.of());
        }
        if (!PcLink.INSTANCE.awaitConnection()) {
            return new Result(PcLink.INSTANCE.isPaused() ? DISCONNECTED : NOT_CONNECTED, Set.of());
        }
        try {
            return new Result("Sent to your PC", Set.of(PcLink.INSTANCE.sendText(text)));
        } catch (JSONException error) {
            return new Result("Beside can't send this", Set.of());
        }
    }

    private static int offer(Context context, Uri file) throws IOException, JSONException {
        // Refuses file:// addresses, which could point at Beside's own private files.
        if (!"content".equals(file.getScheme())) {
            throw new IOException("Only shared content can be sent");
        }
        String name = "Shared file";
        long size = -1;
        String[] columns = {OpenableColumns.DISPLAY_NAME, OpenableColumns.SIZE};
        try (Cursor found = context.getContentResolver().query(file, columns, null, null, null)) {
            if (found != null && found.moveToFirst()) {
                name = found.isNull(0) ? name : found.getString(0);
                size = found.isNull(1) ? size : found.getLong(1);
            }
        }
        InputStream content = context.getContentResolver().openInputStream(file);
        if (content == null) {
            throw new IOException("The file is gone");
        }
        return PcLink.INSTANCE.offerFile(name, size, content);
    }
}
