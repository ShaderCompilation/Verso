package app.versoreader;

import android.database.Cursor;
import android.database.MatrixCursor;
import android.os.Bundle;
import android.os.CancellationSignal;
import android.os.ParcelFileDescriptor;
import android.provider.DocumentsContract;
import android.provider.DocumentsContract.Document;
import android.provider.DocumentsProvider;
import java.io.FileNotFoundException;
import java.util.concurrent.CountDownLatch;

/**
 * Answers for AndroidLinkedTreeTest by document ID. In Java because its process has only the test
 * package's classes, and Kotlin's library is in the app's.
 */
public class TreeProvider extends DocumentsProvider {
    private static final CountDownLatch RELEASE = new CountDownLatch(1);

    @Override
    public boolean onCreate() {
        return true;
    }

    @Override
    public boolean isChildDocument(String parent, String document) {
        return true;
    }

    @Override
    public Cursor queryRoots(String[] projection) {
        return new MatrixCursor(new String[0]);
    }

    @Override
    public Cursor queryDocument(String id, String[] projection) throws FileNotFoundException {
        if (id.equals("gone")) throw new FileNotFoundException(id);
        MatrixCursor cursor = new MatrixCursor(new String[] {Document.COLUMN_MIME_TYPE});
        cursor.addRow(new Object[] {Document.MIME_TYPE_DIR});
        return cursor;
    }

    @Override
    public Cursor queryChildDocuments(String parent, String[] projection, String sortOrder) {
        // Not the order that was asked for.
        MatrixCursor cursor = new MatrixCursor(new String[] {
            Document.COLUMN_LAST_MODIFIED, Document.COLUMN_DOCUMENT_ID, Document.COLUMN_DISPLAY_NAME,
            Document.COLUMN_MIME_TYPE, Document.COLUMN_SIZE,
        });
        Bundle extras = new Bundle();
        switch (parent) {
            case "closed":
                throw new SecurityException(parent);
            case "broken":
                throw new IllegalStateException(parent);
            case "hang":
                // It ignores the cancellation, as providers do.
                try {
                    RELEASE.await();
                } catch (InterruptedException ignored) {
                }
                break;
            case "release":
                RELEASE.countDown();
                break;
            case "loading":
                extras.putBoolean(DocumentsContract.EXTRA_LOADING, true);
                break;
            case "error":
                extras.putString(DocumentsContract.EXTRA_ERROR, "offline");
                break;
            case "root":
                cursor.addRow(new Object[] {null, "sub", "Sub", Document.MIME_TYPE_DIR, null});
                cursor.addRow(new Object[] {7L, "1", "One.epub", "application/epub+zip", 5L});
                cursor.addRow(new Object[] {null, "2", "Two.epub", null, null});
                break;
        }
        cursor.setExtras(extras);
        return cursor;
    }

    @Override
    public ParcelFileDescriptor openDocument(String id, String mode, CancellationSignal signal)
            throws FileNotFoundException {
        throw new FileNotFoundException(id);
    }
}
