package org.readmd.mobile;

import android.system.ErrnoException;
import android.system.Os;
import android.system.OsConstants;
import android.system.StructStat;
import java.io.FileDescriptor;
import java.io.IOException;
import java.nio.file.Path;
import java.security.MessageDigest;
import java.security.NoSuchAlgorithmException;

/** Bind the native registry to one observed regular object and its bytes, not merely a pathname. */
final class AndroidOriginIdentity {
    private AndroidOriginIdentity() {}
    private static String key(StructStat s) {
        return s.st_dev + ":" + s.st_ino + ":" + s.st_ctim.tv_sec + ":" + s.st_ctim.tv_nsec
                + ":" + s.st_mtim.tv_sec + ":" + s.st_mtim.tv_nsec + ":" + s.st_size + ":" + s.st_nlink;
    }
    static String snapshot(Path path) throws IOException {
        try {
            FileDescriptor descriptor = Os.open(path.toString(), OsConstants.O_RDONLY | OsConstants.O_NOFOLLOW | OsConstants.O_CLOEXEC, 0);
            try {
                StructStat before = Os.fstat(descriptor);
                if (!OsConstants.S_ISREG(before.st_mode) || before.st_nlink != 1 || before.st_size > ImportStore.MAX_BYTES) throw new IOException("unconfirmed_copy_object");
                MessageDigest digest = MessageDigest.getInstance("SHA-256");
                long total = 0; byte[] buffer = new byte[32 * 1024];
                for (int n; (n = Os.read(descriptor, buffer, 0, buffer.length)) != 0;) {
                    total += n; if (total > ImportStore.MAX_BYTES) throw new IOException("unconfirmed_copy_budget");
                    digest.update(buffer, 0, n);
                }
                if (total != before.st_size || !key(before).equals(key(Os.fstat(descriptor)))
                        || !key(before).equals(key(Os.lstat(path.toString())))) throw new IOException("unconfirmed_copy_changed");
                StringBuilder hex = new StringBuilder();
                for (byte b : digest.digest()) hex.append(String.format(java.util.Locale.ROOT, "%02x", b & 255));
                return key(before) + ":" + hex;
            } finally {
                // We own Os.open's descriptor. No stream wrapper owns or closes it.
                // Attempt exactly once; retrying a failed close can close a reused fd.
                Os.close(descriptor);
            }
        } catch (ErrnoException error) { throw new IOException("unconfirmed_copy_object", error); }
        catch (NoSuchAlgorithmException impossible) { throw new AssertionError(impossible); }
    }
}
