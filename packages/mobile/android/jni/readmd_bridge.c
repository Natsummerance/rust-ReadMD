#include <jni.h>
#include <stdlib.h>
#include <string.h>
#include "readmd_kernel.h"

static char *utf8_path(JNIEnv *env, jbyteArray value) {
    if (!value) return NULL;
    jsize length = (*env)->GetArrayLength(env, value);
    if (length <= 0) return NULL;
    char *result = calloc((size_t)length + 1, 1);
    if (!result) return NULL;
    (*env)->GetByteArrayRegion(env, value, 0, length, (jbyte *)result);
    if ((*env)->ExceptionCheck(env) || memchr(result, 0, (size_t)length)) {
        free(result);
        return NULL;
    }
    return result;
}

JNIEXPORT jstring JNICALL Java_org_readmd_mobile_NativeKernel_start(
        JNIEnv *env, jclass type, jbyteArray data, jbyteArray assets) {
    (void)type;
    char *data_path = utf8_path(env, data);
    if ((*env)->ExceptionCheck(env)) { free(data_path); return NULL; }
    char *asset_path = utf8_path(env, assets);
    if ((*env)->ExceptionCheck(env)) {
        free(data_path);
        free(asset_path);
        return NULL;
    }
    if (!data_path || !asset_path) {
        free(data_path);
        free(asset_path);
        return (*env)->NewStringUTF(env, "{\"ok\":false,\"error_code\":\"invalid_directory\"}");
    }
    char *result = readmd_kernel_start_private(data_path, asset_path);
    free(data_path);
    free(asset_path);
    /* This ABI result contains only ASCII URLs, session tokens and error codes. */
    jstring output = result ? (*env)->NewStringUTF(env, result) : NULL;
    readmd_kernel_free(result);
    return output;
}
