package org.readmd.mobile;

import java.nio.charset.StandardCharsets;

final class NativeKernel {
    static { System.loadLibrary("readmd_mobile"); }
    private NativeKernel() {}
    private static native String start(byte[] data, byte[] assets);

    static String start(String data, String assets) {
        return start(data.getBytes(StandardCharsets.UTF_8), assets.getBytes(StandardCharsets.UTF_8));
    }
}
