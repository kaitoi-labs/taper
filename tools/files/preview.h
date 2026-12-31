#pragma once
#include <stdbool.h>
#include <stdint.h>
#include <stddef.h>
#ifdef __cplusplus
extern "C" {
#endif
typedef struct {
    float position[3], normal[3];
    uint8_t rgba[4], metallic, roughness, reserved[2];
} DisplayVertex;
// Optional model callback receives a complete list of triangle corners.
// All pointers are borrowed only for the duration of the call. The frame
// callback receives width * height RGB triples and two UTF-8 strings.
bool script_preview(const uint8_t *source, size_t length, uint32_t width, uint32_t height,
                    void *context, bool (*stopped)(void *),
                    void (*frame)(void *, const uint8_t *, const char *, const char *),
                    void (*model)(void *, const DisplayVertex *, size_t));
// As above, with optional indices. If indices is NULL, draw the original
// corner stream. Otherwise draw index_count indices into the vertex buffer.
bool script_preview_indexed(const uint8_t *source, size_t length, uint32_t width, uint32_t height,
                            void *context, bool (*stopped)(void *),
                            void (*frame)(void *, const uint8_t *, const char *, const char *),
                            void (*model)(void *, const DisplayVertex *, size_t, const uint32_t *indices,
                                          size_t index_count));
// A mapped preview emits UV pairs and side x side RGBA tiles before model.
// reserved[0] is the one-based tile number, or zero. Alpha stores roughness.
bool script_preview_mapped(const uint8_t *source, size_t length, uint32_t width, uint32_t height,
                           void *context, bool (*stopped)(void *),
                           void (*frame)(void *, const uint8_t *, const char *, const char *),
                           void (*model)(void *, const DisplayVertex *, size_t, const uint32_t *, size_t),
                           void (*maps)(void *, const float *uv, size_t vertices,
                                        const uint8_t *tiles, size_t side, size_t count));
// The reporting form explains a source-only fallback. The message is
// borrowed for this callback only. A NULL problem callback is allowed.
size_t script_preview_limit(void);
bool script_preview_report(const uint8_t *source, size_t length, uint32_t width, uint32_t height,
                           void *context, bool (*stopped)(void *),
                           void (*frame)(void *, const uint8_t *, const char *, const char *),
                           void (*model)(void *, const DisplayVertex *, size_t, const uint32_t *, size_t),
                           void (*maps)(void *, const float *uv, size_t vertices,
                                        const uint8_t *tiles, size_t side, size_t count),
                           void (*problem)(void *, const char *));
#ifdef __cplusplus
}
#endif
