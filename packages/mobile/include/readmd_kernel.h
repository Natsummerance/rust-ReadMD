#ifndef READMD_KERNEL_H
#define READMD_KERNEL_H
#ifdef __cplusplus
extern "C" {
#endif

/* Absolute UTF-8 paths to the private data directory and bundled web assets.
   Returns owned UTF-8 JSON with either {ok,url} or {ok,error_code}.
   Release each returned string once using readmd_kernel_free. */
char *readmd_kernel_start(const char *data, const char *assets);
/* Native host authenticates only the returned origin with user readmd and
   the returned session-only password. */
char *readmd_kernel_start_private(const char *data, const char *assets);
void readmd_kernel_free(char *result);
void readmd_kernel_stop(void);

#ifdef __cplusplus
}
#endif
#endif
