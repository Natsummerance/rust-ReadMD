#ifndef READMD_KERNEL_H
#define READMD_KERNEL_H
#include <stdint.h>
#include <stddef.h>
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
/* Read-only private-journal verification for native bookmark renewal.
   All arguments are NUL-terminated UTF-8; path must match the completed
   provider operation exactly. Keep the existing native file scope alive.
   Returns 1 only when the completed receipt and current coordinated file
   identity/raw bytes match; every failure returns 0. Grants no file access. */
int32_t readmd_kernel_verify_provider_save(const char *document_id,
                                         const char *operation_id,
                                         const char *path);

/* Synchronous byte-only directory-import helpers. No path authorization,
   filesystem IO or network access. Source bytes keep their original encoding;
   name is a UTF-8 display filename. A nonzero callback result cancels. The
   callback/context remain valid on the calling thread until return only.
   Returned NUL-terminated UTF-8 JSON is owned; free via readmd_kernel_free. */
typedef int32_t (*readmd_import_cancel)(void *context);
char *readmd_kernel_import_references(const uint8_t *source, size_t length,
                                     readmd_import_cancel cancel, void *context);
char *readmd_kernel_check_import_image(const uint8_t *name, size_t name_length,
                                      const uint8_t *source, size_t length,
                                      readmd_import_cancel cancel, void *context);

#ifdef __cplusplus
}
#endif
#endif
