package app.beside.phone;

import android.content.ClipData;
import android.content.ClipboardManager;
import android.content.ContentProvider;
import android.content.ContentValues;
import android.content.Context;
import android.database.Cursor;
import android.database.MatrixCursor;
import android.net.Uri;
import android.os.ParcelFileDescriptor;
import android.provider.OpenableColumns;
import java.io.File;
import java.io.FileNotFoundException;
import java.io.IOException;
import java.nio.file.Files;

/** Holds the picture last copied on the PC, so phone apps can paste it. */
public final class ClipboardPictures extends ContentProvider {
    private static final String AUTHORITY = "app.beside.phone.pictures";
    private static final String TYPE = "image/png";

    static void copy(Context context, byte[] png) throws IOException {
        File folder = folder(context);
        Files.createDirectories(folder.toPath());
        File[] previous = folder.listFiles();
        // A new name each time, because apps remember pictures by their address.
        File picture = new File(folder, System.currentTimeMillis() + ".png");
        Files.write(picture.toPath(), png);
        if (previous != null) {
            for (File old : previous) {
                old.delete();
            }
        }
        Uri address = new Uri.Builder().scheme("content").authority(AUTHORITY).appendPath(picture.getName()).build();
        ClipData clip = ClipData.newUri(context.getContentResolver(), "Picture from PC", address);
        context.getSystemService(ClipboardManager.class).setPrimaryClip(clip);
    }

    private static File folder(Context context) {
        return new File(context.getCacheDir(), "clipboard");
    }

    private File find(Uri address) throws FileNotFoundException {
        String name = address.getLastPathSegment();
        if (name == null || !name.matches("\\d+\\.png")) {
            throw new FileNotFoundException("No such picture");
        }
        return new File(folder(getContext()), name);
    }

    @Override
    public boolean onCreate() {
        return true;
    }

    @Override
    public String getType(Uri address) {
        return TYPE;
    }

    @Override
    public ParcelFileDescriptor openFile(Uri address, String mode) throws FileNotFoundException {
        if (!"r".equals(mode)) {
            throw new FileNotFoundException("Pictures are read-only");
        }
        return ParcelFileDescriptor.open(find(address), ParcelFileDescriptor.MODE_READ_ONLY);
    }

    @Override
    public Cursor query(Uri address, String[] wanted, String selection, String[] arguments, String order) {
        String[] columns = wanted != null ? wanted : new String[] {OpenableColumns.DISPLAY_NAME, OpenableColumns.SIZE};
        MatrixCursor result = new MatrixCursor(columns, 1);
        try {
            File picture = find(address);
            MatrixCursor.RowBuilder row = result.newRow();
            for (String column : columns) {
                if (OpenableColumns.DISPLAY_NAME.equals(column)) {
                    row.add(column, picture.getName());
                } else if (OpenableColumns.SIZE.equals(column)) {
                    row.add(column, picture.length());
                }
            }
        } catch (FileNotFoundException missing) {
            // An empty result tells the app that the picture is gone.
        }
        return result;
    }

    @Override
    public Uri insert(Uri address, ContentValues values) {
        throw new UnsupportedOperationException();
    }

    @Override
    public int delete(Uri address, String selection, String[] arguments) {
        throw new UnsupportedOperationException();
    }

    @Override
    public int update(Uri address, ContentValues values, String selection, String[] arguments) {
        throw new UnsupportedOperationException();
    }
}
