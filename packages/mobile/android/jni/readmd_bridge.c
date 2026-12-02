#include <jni.h>
#include <stdlib.h>
#include <string.h>
#include <pthread.h>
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

/* These helpers deliberately use byte arrays, not JNI modified UTF-8. */
static jbyteArray import_json(JNIEnv *env, const char *json) {
    if (!json || (*env)->ExceptionCheck(env)) return NULL;
    size_t length = strlen(json);
    if (length > 256u * 1024u) return NULL;
    jbyteArray output = (*env)->NewByteArray(env, (jsize)length);
    if (output) (*env)->SetByteArrayRegion(env, output, 0, (jsize)length, (const jbyte *)json);
    return (*env)->ExceptionCheck(env) ? NULL : output;
}
static jbyteArray import_error(JNIEnv *env, int budget) {
    return import_json(env, budget
        ? "{\"ok\":false,\"error_code\":\"directory_import_budget\"}"
        : "{\"ok\":false,\"error_code\":\"directory_import_analysis_failed\"}");
}
static unsigned char *import_copy(JNIEnv *env, jbyteArray source, size_t maximum, size_t *length, int *failure) {
    if (!source) { *failure = 1; return NULL; }
    jsize size = (*env)->GetArrayLength(env, source);
    if ((*env)->ExceptionCheck(env)) { *failure = 1; return NULL; }
    if ((size_t)size > maximum) { *failure = 2; return NULL; }
    unsigned char *bytes = malloc(size ? (size_t)size : 1);
    if (!bytes) { *failure = 1; return NULL; }
    if (size) (*env)->GetByteArrayRegion(env, source, 0, size, (jbyte *)bytes);
    if ((*env)->ExceptionCheck(env)) { free(bytes); *failure = 1; return NULL; }
    *length = (size_t)size;
    return bytes;
}
struct import_cancel_context { JNIEnv *env; jobject thread; jmethodID interrupted; pthread_t owner; };
static int32_t import_cancelled(void *raw) {
    struct import_cancel_context *context = raw;
    if (!pthread_equal(context->owner, pthread_self())) return 1;
    JNIEnv *env = context->env;
    if ((*env)->ExceptionCheck(env)) return 1;
    jboolean result = (*env)->CallBooleanMethod(env, context->thread, context->interrupted);
    return (*env)->ExceptionCheck(env) || result == JNI_TRUE;
}
static int import_cancel_init(JNIEnv *env, struct import_cancel_context *context) {
    jclass thread = (*env)->FindClass(env, "java/lang/Thread");
    if (!thread) return 0;
    jmethodID current = (*env)->GetStaticMethodID(env, thread, "currentThread", "()Ljava/lang/Thread;");
    jmethodID interrupted = current ? (*env)->GetMethodID(env, thread, "isInterrupted", "()Z") : NULL;
    jobject instance = interrupted ? (*env)->CallStaticObjectMethod(env, thread, current) : NULL;
    (*env)->DeleteLocalRef(env, thread);
    if (!instance || (*env)->ExceptionCheck(env)) return 0;
    *context = (struct import_cancel_context){env, instance, interrupted, pthread_self()};
    return 1;
}
JNIEXPORT jbyteArray JNICALL Java_org_readmd_mobile_NativeKernel_importReferences(
        JNIEnv *env, jclass type, jbyteArray source) {
    (void)type;
    int failure = 0; size_t length = 0;
    unsigned char *bytes = import_copy(env, source, 32u * 1024u * 1024u, &length, &failure);
    if (failure) return import_error(env, failure == 2);
    struct import_cancel_context context;
    if (!import_cancel_init(env, &context)) { free(bytes); return import_error(env, 0); }
    char *json = readmd_kernel_import_references(bytes, length, import_cancelled, &context);
    free(bytes);
    (*env)->DeleteLocalRef(env, context.thread);
    jbyteArray output = json ? import_json(env, json) : import_error(env, 0);
    readmd_kernel_free(json);
    return output;
}
JNIEXPORT jbyteArray JNICALL Java_org_readmd_mobile_NativeKernel_checkImportImage(
        JNIEnv *env, jclass type, jbyteArray name, jbyteArray source) {
    (void)type;
    int failure = 0; size_t name_length = 0, length = 0;
    unsigned char *name_bytes = import_copy(env, name, 4096, &name_length, &failure);
    if (failure) return import_error(env, failure == 2);
    unsigned char *bytes = import_copy(env, source, 8u * 1024u * 1024u, &length, &failure);
    if (failure) { free(name_bytes); return import_error(env, failure == 2); }
    struct import_cancel_context context;
    if (!import_cancel_init(env, &context)) { free(name_bytes); free(bytes); return import_error(env, 0); }
    char *json = readmd_kernel_check_import_image(name_bytes, name_length, bytes, length, import_cancelled, &context);
    free(name_bytes); free(bytes);
    (*env)->DeleteLocalRef(env, context.thread);
    jbyteArray output = json ? import_json(env, json) : import_error(env, 0);
    readmd_kernel_free(json);
    return output;
}
