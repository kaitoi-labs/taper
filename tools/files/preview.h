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
#ifdef __cplusplus
}
#endif
