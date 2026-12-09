/* ppmd7_c.c -- FFI anchor around 7-Zip's Ppmd7 (PPMd var.H, 7z range coder)
 *              C reference implementation.
 *
 * The archive surface is the `Ppmd7z_*` entry points (Ppmd7Dec.c/Ppmd7Enc.c):
 * it is what 7zz builds and what the 7z format pins, so the anchor never
 * patches the vendored C files. The shim only supplies the two I/O vtables
 * (IByteIn/IByteOut over memory) and the malloc allocator that the 7z archive
 * glue provides when the reference runs inside 7zz, plus leg granularity:
 * construct+alloc / model reset / range init / symbol walk / flush are each
 * reachable on their own.
 *
 * Bench/test-only: compiled from build.rs behind the `ffi-anchor` feature.
 */
#include "Precomp.h"

#include "Ppmd7.h"

#include <stdint.h>
#include <stdlib.h>
#include <string.h>

typedef struct {
  IByteIn iface; /* Read fn pointer must be the first member */
  const Byte *buf;
  size_t pos;
  size_t len;
} MemByteIn;

static Byte mem_byte_in_read(IByteInPtr p)
{
  MemByteIn *s = (MemByteIn *)p;
  return s->pos < s->len ? s->buf[s->pos++] : 0;
}

typedef struct {
  IByteOut iface; /* Write fn pointer must be the first member */
  Byte *buf;
  size_t pos;
  size_t len;
  int overflow;
} MemByteOut;

static void mem_byte_out_write(IByteOutPtr p, Byte b)
{
  MemByteOut *s = (MemByteOut *)p;
  if (s->pos < s->len)
    s->buf[s->pos++] = b;
  else
    s->overflow = 1;
}

static void *sz_alloc(ISzAllocPtr p, size_t size)
{
  (void)p;
  void *v = malloc(size);
  /* PPMD7_ANCHOR_POISON=1/2: fill fresh model memory with a deterministic
   * pattern — makes results independent of the prior heap history, to show
   * where the reference reads memory it did not write first. */
  const char *poison = getenv("PPMD7_ANCHOR_POISON");
  if (poison && v)
    memset(v, poison[0] == '2' ? 0xCD : 0xCC, size);
  return v;
}

static void sz_free(ISzAllocPtr p, void *addr)
{
  (void)p;
  free(addr);
}

static const ISzAlloc sz_alloc_vt = { sz_alloc, sz_free };

/* Opaque anchor: one Ppmd7 model + its memory I/O attachments. */
typedef struct {
  CPpmd7 model;
  MemByteIn in;
  MemByteOut out;
  UInt32 mem_size; /* the size the model memory was allocated with */
  int model_live;  /* 0: not constructed/allocated yet */
} Ppmd7CA;

/* Point the model's I/O vtables at the given windows. */
static void ppmd7_c_wire_in(Ppmd7CA *a, const uint8_t *src, size_t src_len)
{
  a->in.iface.Read = mem_byte_in_read;
  a->in.buf = src;
  a->in.pos = 0;
  a->in.len = src_len;
  a->model.rc.dec.Stream = &a->in.iface;
}

static void ppmd7_c_wire_out(Ppmd7CA *a, uint8_t *dst, size_t dst_cap)
{
  a->out.iface.Write = mem_byte_out_write;
  a->out.buf = dst;
  a->out.pos = 0;
  a->out.len = dst_cap;
  a->out.overflow = 0;
  a->model.rc.enc.Stream = &a->out.iface;
}

/* ---------- lifecycle ---------- */

Ppmd7CA *ppmd7_c_new(uint32_t mem_size)
{
  Ppmd7CA *a = (Ppmd7CA *)calloc(1, sizeof(Ppmd7CA));
  if (!a)
    return NULL;
  a->mem_size = (UInt32)mem_size;
  /* model_live stays 0: Construct+Alloc happen lazily in alloc_model /
   * decode_full / encode_full, exactly when the 7z archive glue would
   * allocate it. `mem_size == 0` models "constructor only". */
  return a;
}

void ppmd7_c_delete(Ppmd7CA *a)
{
  if (!a)
    return;
  Ppmd7_Free(&a->model, &sz_alloc_vt);
  free(a);
}

/* ---------- leg 1: model allocation + restart (archive props step) ---------- */

/* Construct + Alloc (no restart). Returns 0 ok, -1 alloc failure. */
int64_t ppmd7_c_alloc_model(Ppmd7CA *a)
{
  if (!a->model_live)
  {
    Ppmd7_Construct(&a->model);
    if (!Ppmd7_Alloc(&a->model, a->mem_size, &sz_alloc_vt))
      return -1;
    a->model_live = 1;
  }
  return 0;
}

/* Ppmd7_Init = table reset + RestartModel (the 7z props step). */
void ppmd7_c_model_reset(Ppmd7CA *a, unsigned order)
{
  Ppmd7_Init(&a->model, order);
}

/* ---------- leg 2: range-coder header init (first 5 stream bytes) ---------- */

int64_t ppmd7_c_range_init_decode(Ppmd7CA *a, const uint8_t *src, size_t src_len)
{
  ppmd7_c_wire_in(a, src, src_len);
  if (!Ppmd7z_RangeDec_Init(&a->model.rc.dec))
    return -1;
  return 0;
}

/* ---------- leg 3: decode walk (Ppmd7z_DecodeSymbol loop) ----------
 * Returns out_len on success; -1 symbol error; -2 end-of-stream marker
 * hit before producing out_len bytes. */
int64_t ppmd7_c_decode_walk(Ppmd7CA *a, uint8_t *out, size_t out_len)
{
  CPpmd7 *p = &a->model;
  for (size_t i = 0; i < out_len; i++)
  {
    int sym = Ppmd7z_DecodeSymbol(p);
    if (sym < 0)
    {
      if (sym == PPMD7_SYM_END)
        return -2;
      return -1;
    }
    out[i] = (uint8_t)sym;
  }
  return (int64_t)out_len;
}

/* ---------- decode, whole call: alloc + reset + range init + walk ---------- */

int64_t ppmd7_c_decode_full(
    Ppmd7CA *a,
    const uint8_t *src,
    size_t src_len,
    uint8_t *out,
    size_t out_len,
    unsigned order)
{
  if (ppmd7_c_alloc_model(a) != 0)
    return -1;
  ppmd7_c_model_reset(a, order);
  if (ppmd7_c_range_init_decode(a, src, src_len) != 0)
    return -1;
  return ppmd7_c_decode_walk(a, out, out_len);
}

/* ---------- encode: range-encoder init + full walk + carryless flush ----------
 * Returns the number of emitted packed bytes; -1 overflow/error. */
int64_t ppmd7_c_encode_walk(
    Ppmd7CA *a,
    const uint8_t *src,
    size_t src_len,
    uint8_t *dst,
    size_t dst_cap)
{
  ppmd7_c_wire_out(a, dst, dst_cap);
  Ppmd7z_Init_RangeEnc(&a->model);
  Ppmd7z_EncodeSymbols(&a->model, src, src + src_len);
  Ppmd7z_Flush_RangeEnc(&a->model);
  if (a->out.overflow)
    return -1;
  return (int64_t)a->out.pos;
}

/* ---------- encode, whole call: alloc + reset + walk + flush ---------- */

int64_t ppmd7_c_encode_full(
    Ppmd7CA *a,
    const uint8_t *src,
    size_t src_len,
    uint8_t *dst,
    size_t dst_cap,
    unsigned order)
{
  if (ppmd7_c_alloc_model(a) != 0)
    return -1;
  ppmd7_c_model_reset(a, order);
  return ppmd7_c_encode_walk(a, src, src_len, dst, dst_cap);
}
