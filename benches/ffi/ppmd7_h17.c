/* The py7zr/pyppmd vendored PPMd var.H-lineage C (2017 Pavlov snapshot,
 * `external/ppmd-h`) — bench/test oracle leg `h17`.
 *
 * Provenance receipt: the original Shkarin tarball (compression.ru/ds) is
 * offline with no wayback snapshots; this PyPI-shipped C copy labels itself
 * "based on PPMd var.H (2001): Dmitry Shkarin" and is a Pavlov-era C of the
 * var.H lineage (its own decoder carries `Ppmd7_DecodeSymbol(p, rc)` with a
 * separate range coder, unlike 26.06's `Ppmd7z_DecodeSymbol(p)`).
 * Every exported symbol is renamed to an `h17_` prefix so the 26.06 leg
 * (`ppmd7_c.c`) links in the same binary.
 */
#include <stdlib.h>
#include <string.h>

#define Ppmd7_Construct h17_Ppmd7_Construct
#define Ppmd7_Alloc h17_Ppmd7_Alloc
#define Ppmd7_Free h17_Ppmd7_Free
#define Ppmd7_Init h17_Ppmd7_Init
#define Ppmd7_Update1 h17_Ppmd7_Update1
#define Ppmd7_Update1_0 h17_Ppmd7_Update1_0
#define Ppmd7_UpdateBin h17_Ppmd7_UpdateBin
#define Ppmd7_Update2 h17_Ppmd7_Update2
#define Ppmd7_MakeEscFreq h17_Ppmd7_MakeEscFreq
#define Ppmd7z_RangeDec_CreateVTable h17_Ppmd7z_RangeDec_CreateVTable
#define Ppmd7z_RangeDec_Init h17_Ppmd7z_RangeDec_Init
#define Ppmd7_DecodeSymbol h17_Ppmd7_DecodeSymbol
#define Ppmd7z_RangeEnc_Init h17_Ppmd7z_RangeEnc_Init
#define Ppmd7z_RangeEnc_FlushData h17_Ppmd7z_RangeEnc_FlushData
#define Ppmd7_EncodeSymbol h17_Ppmd7_EncodeSymbol
#define PPMD7_kExpEscape h17_PPMD7_kExpEscape

#include "Ppmd7.c"
#include "Ppmd7Dec.c"
#include "Ppmd7Enc.c"

typedef struct
{
  IByteIn vt;
  const Byte *buf;
  size_t pos, len;
} h17_in;

static Byte h17_in_read(const IByteIn *p)
{
  h17_in *s = (h17_in *)p;
  return s->pos < s->len ? s->buf[s->pos++] : 0;
}

typedef struct
{
  IByteOut vt;
  Byte *buf;
  size_t pos, cap;
  int overflow;
} h17_out;

static void h17_out_write(const IByteOut *p, Byte b)
{
  h17_out *s = (h17_out *)p;
  if (s->pos < s->cap)
    s->buf[s->pos++] = b;
  else
    s->overflow = 1;
}

/* 2017's IAlloc takes plain (size) / (address) calls. */
static void *h17_alloc(size_t size)
{
  return malloc(size);
}

static void h17_free(void *a)
{
  free(a);
}

static const IAlloc h17_alloc_vt = { h17_alloc, h17_free };

/* encode: 0 ok (dst_len set), 1 alloc/parameter failure, 2 dst overflow. */
int jz_h17_ppmd7_encode(const Byte *src, size_t src_len, unsigned order, unsigned mem,
    Byte *dst, size_t dst_cap, size_t *dst_len)
{
  h17_out out = {{ h17_out_write }, dst, 0, dst_cap, 0};
  CPpmd7z_RangeEnc enc;
  CPpmd7 *p;
  size_t i;
  *dst_len = 0;
  if (order < PPMD7_MIN_ORDER || order > PPMD7_MAX_ORDER)
    return 1;
  p = (CPpmd7 *)malloc(sizeof(CPpmd7));
  if (!p)
    return 1;
  h17_Ppmd7_Construct(p);
  if (!h17_Ppmd7_Alloc(p, (UInt32)mem, &h17_alloc_vt))
  {
    free(p);
    return 1;
  }
  h17_Ppmd7_Init(p, order);
  enc.Stream = &out.vt;
  h17_Ppmd7z_RangeEnc_Init(&enc);
  for (i = 0; i < src_len; i++)
    h17_Ppmd7_EncodeSymbol(p, &enc, src[i]);
  h17_Ppmd7z_RangeEnc_FlushData(&enc);
  *dst_len = out.pos;
  h17_Ppmd7_Free(p, &h17_alloc_vt);
  free(p);
  return out.overflow ? 2 : 0;
}

/* decode: 0 ok, 1 alloc/init failure, 2 corrupt stream. */
int jz_h17_ppmd7_decode(const Byte *src, size_t src_len, unsigned order, unsigned mem,
    Byte *dst, size_t out_len)
{
  h17_in in;
  CPpmd7z_RangeDec dec;
  CPpmd7 *p;
  size_t done = 0;
  if (order < PPMD7_MIN_ORDER || order > PPMD7_MAX_ORDER)
    return 1;
  p = (CPpmd7 *)malloc(sizeof(CPpmd7));
  if (!p)
    return 1;
  h17_Ppmd7_Construct(p);
  if (!h17_Ppmd7_Alloc(p, (UInt32)mem, &h17_alloc_vt))
  {
    free(p);
    return 1;
  }
  h17_Ppmd7_Init(p, order);
  dec.Stream = &in.vt;
  in.vt.Read = h17_in_read;
  in.buf = src;
  in.pos = 0;
  in.len = src_len;
  if (!h17_Ppmd7z_RangeDec_Init(&dec))
  {
    h17_Ppmd7_Free(p, &h17_alloc_vt);
    free(p);
    return 1;
  }
  while (done < out_len)
  {
    const int sym = h17_Ppmd7_DecodeSymbol(p, &dec);
    if (sym < 0)
    {
      h17_Ppmd7_Free(p, &h17_alloc_vt);
      free(p);
      return 2;
    }
    dst[done++] = (Byte)sym;
  }
  h17_Ppmd7_Free(p, &h17_alloc_vt);
  free(p);
  return 0;
}
