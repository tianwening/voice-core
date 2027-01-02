#ifndef VOICE_CORE_H
#define VOICE_CORE_H

#include <stdint.h>

#ifdef __cplusplus
extern "C" {
#endif

char *voice_core_version(void);
uint32_t voice_core_pcm_sample_rate_hz(void);
uint8_t voice_core_pcm_channels(void);
char *voice_core_clean_transcript(const char *text_utf8);
int32_t voice_core_validate_sha256(const char *digest_utf8);
void voice_core_string_free(char *ptr);

#ifdef __cplusplus
}
#endif

#endif
