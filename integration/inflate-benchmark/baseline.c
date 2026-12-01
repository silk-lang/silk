// The C baselines of the inflate benchmark: system zlib, zlib-ng or libdeflate on the same pack
// the Silk program reads, with the same modes and the same output lines.
//
//   baseline <chunk|whole|crc> <rounds> <pack>
//
// Build it with exactly one of -DUSE_ZLIB, -DUSE_ZLIB_NG and -DUSE_LIBDEFLATE, which picks the
// library it measures. The pack is "SILKGZ1\0", a u32 count, then per entry a u32 name length,
// the name, the u64 compressed and decompressed lengths and the gzip bytes, all little-endian.
// Each mode prints one line per entry: name, compressed bytes, output bytes, the fastest round in
// nanoseconds and the CRC-32 of the output in decimal.
//
// `chunk` decodes into a 64 KiB buffer that it reuses, `whole` into one buffer that holds the
// output, and `crc` only checksums the decoded bytes. libdeflate has no streaming decoder, so it
// has no `chunk` mode.
#define _POSIX_C_SOURCE 200809L
#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <time.h>

#if defined(USE_ZLIB_NG)
#include <zlib-ng.h>
#define Z(name) zng_##name
#define Z_STREAM zng_stream
#elif defined(USE_ZLIB)
#include <zlib.h>
#define Z(name) name
#define Z_STREAM z_stream
#elif defined(USE_LIBDEFLATE)
#include <libdeflate.h>
#else
#error "define one of USE_ZLIB, USE_ZLIB_NG and USE_LIBDEFLATE"
#endif

#define CHUNK 65536

typedef struct {
  const char *name;
  uint32_t name_length;
  const uint8_t *gzip;
  uint64_t gzip_length;
  uint64_t raw_length;
  uint64_t best;
  uint32_t crc;
} Entry;

static uint64_t now(void) {
  struct timespec time;
  clock_gettime(CLOCK_MONOTONIC, &time);
  return (uint64_t)time.tv_sec * 1000000000u + (uint64_t)time.tv_nsec;
}

static void fail(const char *message, const Entry *entry) {
  fprintf(stderr, "baseline: %s: %.*s\n", message, entry ? (int)entry->name_length : 0, entry ? entry->name : "");
  exit(1);
}

static uint64_t read64(const uint8_t *at) {
  uint64_t value;
  memcpy(&value, at, 8);
  return value;
}

#if defined(USE_LIBDEFLATE)
static struct libdeflate_decompressor *decompressor;

// Decodes `entry` into `output`, which holds `room` bytes, and answers the bytes written.
static uint64_t decode_whole(const Entry *entry, uint8_t *output, uint64_t room) {
  size_t written = 0;
  if (libdeflate_gzip_decompress(decompressor, entry->gzip, entry->gzip_length, output, room, &written) !=
      LIBDEFLATE_SUCCESS)
    fail("decode", entry);
  return written;
}

static uint32_t checksum(const uint8_t *bytes, uint64_t length) { return libdeflate_crc32(0, bytes, length); }
#else
static Z_STREAM stream;

// Decodes `entry` into `output`, a buffer of `room` bytes when `whole` is set and of CHUNK bytes
// reused for every step otherwise, and answers the bytes written.
static uint64_t decode_stream(const Entry *entry, uint8_t *output, uint64_t room, int whole) {
  uint64_t written = 0;
  Z(inflateReset)(&stream);
  stream.next_in = (void *)entry->gzip;
  stream.avail_in = (uint32_t)entry->gzip_length;
  int result = Z_OK;
  while (result == Z_OK) {
    stream.next_out = whole ? output + written : output;
    stream.avail_out = whole ? (uint32_t)(room - written) : CHUNK;
    const uint32_t free = stream.avail_out;
    result = Z(inflate)(&stream, Z_NO_FLUSH);
    written += free - stream.avail_out;
  }
  if (result != Z_STREAM_END) fail("decode", entry);
  return written;
}

static uint64_t decode_whole(const Entry *entry, uint8_t *output, uint64_t room) {
  return decode_stream(entry, output, room, 1);
}

static uint32_t checksum(const uint8_t *bytes, uint64_t length) {
  return (uint32_t)Z(crc32)(0, bytes, (uint32_t)length);
}
#endif

int main(int argc, char **argv) {
  if (argc != 4) {
    fprintf(stderr, "usage: baseline <chunk|whole|crc> <rounds> <pack>\n");
    return 2;
  }
  const char *mode = argv[1];
  const int rounds = atoi(argv[2]);
  FILE *file = fopen(argv[3], "rb");
  if (!file) fail("cannot open the pack", NULL);
  fseek(file, 0, SEEK_END);
  const long size = ftell(file);
  fseek(file, 0, SEEK_SET);
  uint8_t *pack = malloc((size_t)size);
  if (!pack || fread(pack, 1, (size_t)size, file) != (size_t)size) fail("cannot read the pack", NULL);
  fclose(file);
  if (memcmp(pack, "SILKGZ1", 8) != 0) fail("not a pack", NULL);
  uint32_t count;
  memcpy(&count, pack + 8, 4);
  Entry *entries = calloc(count, sizeof(Entry));
  const uint8_t *at = pack + 12;
  uint64_t largest = 0;
  for (uint32_t index = 0; index < count; index++) {
    Entry *entry = &entries[index];
    memcpy(&entry->name_length, at, 4);
    entry->name = (const char *)at + 4;
    at += 4 + entry->name_length;
    entry->gzip_length = read64(at);
    entry->raw_length = read64(at + 8);
    entry->gzip = at + 16;
    at += 16 + entry->gzip_length;
    entry->best = UINT64_MAX;
    if (entry->raw_length > largest) largest = entry->raw_length;
  }
  const int crc_only = strcmp(mode, "crc") == 0;
  const int whole = strcmp(mode, "whole") == 0;
  if (!crc_only && !whole && strcmp(mode, "chunk") != 0) fail("the modes are chunk, whole and crc", NULL);
#if defined(USE_LIBDEFLATE)
  decompressor = libdeflate_alloc_decompressor();
  if (!crc_only && !whole) fail("libdeflate has no chunk mode", NULL);
#else
  if (Z(inflateInit2)(&stream, 15 + 16) != Z_OK) fail("inflateInit2", NULL);
#endif
  uint8_t *output = malloc(largest + CHUNK);
  // The `crc` mode decodes every entry once, before the rounds, so a round is only checksums.
  uint8_t **decoded = calloc(count, sizeof(uint8_t *));
  for (uint32_t index = 0; crc_only && index < count; index++) {
    const Entry *entry = &entries[index];
    decoded[index] = malloc(entry->raw_length + 1);
    if (decode_whole(entry, decoded[index], entry->raw_length + 1) != entry->raw_length) fail("decode", entry);
  }

  for (int round = 0; round < rounds; round++) {
    for (uint32_t index = 0; index < count; index++) {
      Entry *entry = &entries[index];
      uint64_t elapsed;
      uint32_t crc = 0;
      if (crc_only) {
        const uint64_t start = now();
        crc = checksum(decoded[index], entry->raw_length);
        elapsed = now() - start;
      } else {
        const uint64_t start = now();
#if defined(USE_LIBDEFLATE)
        const uint64_t written = decode_whole(entry, output, largest);
#else
        const uint64_t written = decode_stream(entry, output, largest, whole);
#endif
        elapsed = now() - start;
        if (written != entry->raw_length) fail("decode", entry);
#if defined(USE_LIBDEFLATE)
        crc = libdeflate_crc32(0, output, written);
#else
        // The gzip trailer the decoder verified holds the CRC-32 of the output.
        memcpy(&crc, entry->gzip + entry->gzip_length - 8, 4);
#endif
      }
      if (elapsed < entry->best) entry->best = elapsed;
      entry->crc = crc;
    }
  }
  for (uint32_t index = 0; index < count; index++) {
    const Entry *entry = &entries[index];
    printf("%.*s\t%llu\t%llu\t%llu\t%u\n", (int)entry->name_length, entry->name,
           (unsigned long long)entry->gzip_length, (unsigned long long)entry->raw_length,
           (unsigned long long)entry->best, entry->crc);
  }
  return 0;
}
