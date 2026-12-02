package org.readmd.mobile;

import java.nio.charset.StandardCharsets;

final class NativeKernel {
    static { System.loadLibrary("readmd_mobile"); }
    private NativeKernel() {}
    private static native String start(byte[] data, byte[] assets);
    private static native byte[] importReferences(byte[] source);
    private static native byte[] checkImportImage(byte[] name, byte[] source);

    static String start(String data, String assets) {
        return start(data.getBytes(StandardCharsets.UTF_8), assets.getBytes(StandardCharsets.UTF_8));
    }
    static String importReferencesJson(byte[] source) {
        byte[] result = importReferences(source);
        return result == null ? null : new String(result, StandardCharsets.UTF_8);
    }
    static String checkImportImageJson(String name, byte[] source) {
        byte[] result = checkImportImage(name.getBytes(StandardCharsets.UTF_8), source);
        return result == null ? null : new String(result, StandardCharsets.UTF_8);
    }
}
