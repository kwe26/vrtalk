package app.vrtalk;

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

/**
 * Where the phone's camera app puts the photo of a page: one file inside this app, so that it never
 * gets into the gallery. Only a camera that was handed the address may write there.
 */
public final class Photos extends ContentProvider {
    static final Uri PAGE = Uri.parse("content://app.vrtalk.photos/page.jpg");

    static File file(Context context) { return new File(context.getCacheDir(), "page.jpg"); }

    @Override public boolean onCreate() { return true; }

    @Override public ParcelFileDescriptor openFile(Uri uri, String mode) throws FileNotFoundException {
        if (!PAGE.equals(uri)) throw new FileNotFoundException();
        return ParcelFileDescriptor.open(file(getContext()), ParcelFileDescriptor.parseMode(mode));
    }

    @Override public String getType(Uri uri) { return "image/jpeg"; }

    @Override public Cursor query(Uri uri, String[] columns, String where, String[] with, String order) {
        MatrixCursor answer = new MatrixCursor(new String[] {OpenableColumns.DISPLAY_NAME, OpenableColumns.SIZE});
        if (PAGE.equals(uri)) answer.addRow(new Object[] {"page.jpg", file(getContext()).length()});
        return answer;
    }

    @Override public Uri insert(Uri uri, ContentValues values) { return null; }

    @Override public int delete(Uri uri, String where, String[] with) { return 0; }

    @Override public int update(Uri uri, ContentValues values, String where, String[] with) { return 0; }
}
