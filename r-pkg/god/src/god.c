/* What god's R side does in C, which is what R does on one core.
 *
 * A question about a million rows takes DuckDB a few milliseconds. To hand it the table, to pick
 * the answer's rows out of the reader's own columns, and to start the engine as a program each took
 * longer than that (2026-12-26). So there are seven functions here, and no rule of the grammar:
 *
 *   C_god_engine   the engine, called in this process
 *   C_god_factors  which column is a factor with a number that is none of its levels'
 *   C_god_sorted   whether a table stands in an order already
 *   C_god_text     columns of text as DuckDB reads them soonest, by number where that does
 *   C_god_parts    a table as several, each a window onto some of its rows
 *   C_god_places   what the places of an answer's rows say: their order, and whose rows they are
 *   C_god_pick     columns at those places
 *
 * Only R's own thread calls R. The others read and write memory they were given an address of, so
 * `god_check_whole` in `rows.R` has looked at a table before any of this does: every column is as
 * long as the table, and C_god_factors found nothing.
 */

#ifdef _WIN32
#define WIN32_LEAN_AND_MEAN
#include <windows.h>
#else
#include <unistd.h>
#endif
#include <pthread.h>
#include <stdint.h>
#include <stdlib.h>
#include <string.h>

#define R_NO_REMAP
#include <R.h>
#include <Rinternals.h>
#include <R_ext/Altrep.h>
#include <R_ext/Rdynload.h>

/* -- several cores ---------------------------------------------------------------------------- */

#define MOST 8

/* With fewer rows than this, to start the threads takes longer than to do without them. */
#define FEW 50000

typedef void (*stretch)(void *work, R_xlen_t from, R_xlen_t to, int which);

typedef struct {
  stretch run;
  void *work;
  R_xlen_t from, to;
  int which, started;
  pthread_t thread;
} share;

static int cores(void) {
#ifdef _WIN32
  SYSTEM_INFO info;
  GetSystemInfo(&info);
  long found = (long) info.dwNumberOfProcessors;
#else
  long found = sysconf(_SC_NPROCESSORS_ONLN);
#endif
  return found < 1 ? 1 : found > MOST ? MOST : (int) found;
}

static void *run_share(void *given) {
  share *mine = (share *) given;
  mine->run(mine->work, mine->from, mine->to, mine->which);
  return NULL;
}

/* Do `n` rows in as many stretches as there are cores to run them, and say how many that was. */
static int over_rows(R_xlen_t n, stretch run, void *work) {
  share all[MOST];
  int count = n < FEW ? 1 : cores();
  for (int i = count - 1; i >= 0; i--) {
    all[i].run = run;
    all[i].work = work;
    all[i].from = n * i / count;
    all[i].to = n * (i + 1) / count;
    all[i].which = i;
    all[i].started = i > 0 && pthread_create(&all[i].thread, NULL, run_share, &all[i]) == 0;
    /* The first is this thread's, and one that no thread could be had for. */
    if (!all[i].started) run_share(&all[i]);
  }
  for (int i = 1; i < count; i++) if (all[i].started) pthread_join(all[i].thread, NULL);
  return count;
}

/* -- the engine, in this process --------------------------------------------------------------- */

typedef struct {
  unsigned char *out;
  size_t out_len;
  unsigned char *err;
  size_t err_len;
  int status;
} engine_answer;

typedef void (*engine_ask)(size_t count, const unsigned char *request, size_t len, engine_answer *answer);
typedef void (*engine_release)(engine_answer *answer);

typedef struct {
  engine_ask ask;
  engine_release release;
  size_t count, len;
  const unsigned char *request;
  engine_answer answer;
  int held;
} question;

static SEXP one_text(const unsigned char *text, size_t len) {
  SEXP out = PROTECT(Rf_allocVector(STRSXP, 1));
  SET_STRING_ELT(out, 0, Rf_mkCharLenCE(len ? (const char *) text : "", (int) len, CE_UTF8));
  UNPROTECT(1);
  return out;
}

static SEXP asked(void *given) {
  question *q = (question *) given;
  q->ask(q->count, q->request, q->len, &q->answer);
  q->held = 1;
  /* A question the library leaves to the program, such as a very long one. */
  if (q->answer.status < 0) return R_NilValue;
  SEXP out = PROTECT(Rf_allocVector(VECSXP, 3));
  SET_VECTOR_ELT(out, 0, one_text(q->answer.out, q->answer.out_len));
  SET_VECTOR_ELT(out, 1, one_text(q->answer.err, q->answer.err_len));
  SET_VECTOR_ELT(out, 2, Rf_ScalarInteger(q->answer.status));
  UNPROTECT(1);
  return out;
}

static void released(void *given) {
  question *q = (question *) given;
  if (q->held) q->release(&q->answer);
}

/* `words` is the arguments and then the text the program would read. The answer is what it would
 * have written, what it would have said, and its exit code; NULL is a question for the program. */
SEXP god_engine(SEXP ask, SEXP release, SEXP words) {
  question q;
  memset(&q, 0, sizeof q);
  q.ask = (engine_ask) R_ExternalPtrAddrFn(ask);
  q.release = (engine_release) R_ExternalPtrAddrFn(release);
  if (!q.ask || !q.release) return R_NilValue;
  R_xlen_t count = XLENGTH(words);
  for (R_xlen_t i = 0; i < count; i++) q.len += (size_t) LENGTH(STRING_ELT(words, i)) + 1;
  unsigned char *request = (unsigned char *) R_alloc(q.len, 1), *at = request;
  for (R_xlen_t i = 0; i < count; i++) {
    size_t len = (size_t) LENGTH(STRING_ELT(words, i));
    memcpy(at, CHAR(STRING_ELT(words, i)), len);
    at[len] = 0;
    at += len + 1;
  }
  q.request = request;
  q.count = (size_t) (count - 1);
  q.len -= 1;
  return R_ExecWithCleanup(asked, &q, released, &q);
}

/* -- a factor's numbers ------------------------------------------------------------------------ */

typedef struct {
  const int *number;
  unsigned levels;
  int outside;
} within;

static void look_within(void *given, R_xlen_t from, R_xlen_t to, int which) {
  within *w = (within *) given;
  int out = 0;
  for (R_xlen_t i = from; i < to; i++) out |= (w->number[i] != NA_INTEGER) & ((unsigned) w->number[i] - 1u >= w->levels);
  if (out) __atomic_store_n(&w->outside, 1, __ATOMIC_RELAXED);
}

/* Which of these columns, counted from 1, is a factor that has not a level for each of its numbers,
 * and 0 where none is. R makes no such factor, and lets one be put together by hand. */
SEXP god_factors(SEXP columns) {
  int k = (int) XLENGTH(columns);
  for (int c = 0; c < k; c++) {
    SEXP column = VECTOR_ELT(columns, c), levels = Rf_getAttrib(column, R_LevelsSymbol);
    if (!Rf_inherits(column, "factor")) continue;
    if (TYPEOF(column) != INTSXP || TYPEOF(levels) != STRSXP) return Rf_ScalarInteger(c + 1);
    within w = {INTEGER_RO(column), (unsigned) XLENGTH(levels), 0};
    over_rows(XLENGTH(column), look_within, &w);
    if (w.outside) return Rf_ScalarInteger(c + 1);
  }
  return Rf_ScalarInteger(0);
}

/* -- text by number ---------------------------------------------------------------------------- */

/* **R keeps one copy of each different text**, so two that are alike are at one address, and a column
 * of a few different ones is numbered by its addresses: a million rows in a millisecond, with no
 * letter read. The numbers follow the letters, byte by byte, as DuckDB orders text. */
typedef struct {
  SEXP *slot, *found;
  int *number;
  int bits, count, able;
} texts;

/* Room for `1 << bits` texts, of which half are to be used. */
static int with_room(texts *met, int bits) {
  size_t slots = (size_t) 1 << bits;
  SEXP *slot = (SEXP *) calloc(slots, sizeof(SEXP)), *found = (SEXP *) realloc(met->found, slots / 2 * sizeof(SEXP));
  int *number = (int *) malloc(slots * sizeof(int));
  if (found) met->found = found;
  if (!slot || !found || !number) {
    free(slot);
    free(number);
    return 0;
  }
  free(met->slot);
  free(met->number);
  met->slot = slot;
  met->number = number;
  met->bits = bits;
  return 1;
}

static size_t slot_of(const texts *met, SEXP text) {
  size_t at = (size_t) (((uint64_t) (uintptr_t) text * UINT64_C(0x9E3779B97F4A7C15)) >> (64 - met->bits));
  while (met->slot[at] && met->slot[at] != text) at = (at + 1) & (((size_t) 1 << met->bits) - 1);
  return at;
}

/* Which of the texts met so far this is, counted from 1, and 0 where there is no memory for it. */
static int told_apart(texts *met, SEXP text) {
  size_t at = met->bits ? slot_of(met, text) : 0;
  if (met->bits && met->slot[at]) return met->number[at];
  if (!met->bits || met->count == 1 << (met->bits - 1)) {
    if (!with_room(met, met->bits ? met->bits + 2 : 10)) return 0;
    for (int i = 0; i < met->count; i++) {
      at = slot_of(met, met->found[i]);
      met->slot[at] = met->found[i];
      met->number[at] = i + 1;
    }
    at = slot_of(met, text);
  }
  met->slot[at] = text;
  met->found[met->count] = text;
  return met->number[at] = ++met->count;
}

static void forget(texts *met) {
  free(met->slot);
  free(met->found);
  free(met->number);
}

typedef struct {
  const SEXP *text;
  SEXP missing;
  int *code, *becomes[MOST];
  texts met[MOST + 1];
  int most, stopped;
} numbering;

static void number_texts(void *given, R_xlen_t from, R_xlen_t to, int which) {
  numbering *w = (numbering *) given;
  texts met = w->met[which];
  for (R_xlen_t i = from; i < to; i++) {
    SEXP text = w->text[i];
    int number = text == w->missing ? 0 : told_apart(&met, text);
    if (met.count > w->most || (!number && text != w->missing)) {
      __atomic_store_n(&w->stopped, 1, __ATOMIC_RELAXED);
      break;
    }
    w->code[i] = number;
  }
  w->met[which] = met;
}

static void number_again(void *given, R_xlen_t from, R_xlen_t to, int which) {
  numbering *w = (numbering *) given;
  const int *becomes = w->becomes[which];
  for (R_xlen_t i = from; i < to; i++) w->code[i] = becomes[w->code[i]];
}

static int is_utf8(const unsigned char *c) {
  while (*c) {
    if (*c < 0x80) {
      c++;
      continue;
    }
    int more = *c < 0xC2 ? 0 : *c < 0xE0 ? 1 : *c < 0xF0 ? 2 : *c < 0xF5 ? 3 : 0;
    /* Letters written longer than they have to be, halves of a pair, and past the last there is. */
    if (!more || (*c == 0xE0 && c[1] < 0xA0) || (*c == 0xED && c[1] > 0x9F) || (*c == 0xF0 && c[1] < 0x90) || (*c == 0xF4 && c[1] > 0x8F)) return 0;
    for (c++; more; more--, c++) if ((*c & 0xC0) != 0x80) return 0;
  }
  return 1;
}

/* Whether DuckDB can read a text as R has it, in UTF-8. R marks some text with what it is written in,
 * and other text is in what this computer writes, which `here` says is UTF-8 or not. */
static int as_it_is(SEXP text, int here) {
  if (text == NA_STRING) return 1;
  switch (Rf_getCharCE(text)) {
  case CE_UTF8: return 1;
  case CE_NATIVE: break;
  default: return 0;
  }
  const unsigned char *c = (const unsigned char *) CHAR(text);
  if (here) return is_utf8(c);
  while (*c && *c < 0x80) c++;
  return !*c;
}

typedef struct {
  SEXP text;
  int was;
} level;

static int by_letters(const void *a, const void *b) {
  return strcmp(CHAR(((const level *) a)->text), CHAR(((const level *) b)->text));
}

/* Put `count` texts in the order of their letters. `becomes` says the number of each, counted from
 * 1, and the answer is the texts in that order. NULL where one is missing or not UTF-8. */
static SEXP in_letters_order(const SEXP *text, int count, int here, int *becomes) {
  level *all = (level *) R_alloc((size_t) count + 1, sizeof(level));
  for (int i = 0; i < count; i++) {
    if (text[i] == NA_STRING || !as_it_is(text[i], here)) return R_NilValue;
    all[i].text = text[i];
    all[i].was = i + 1;
  }
  qsort(all, (size_t) count, sizeof(level), by_letters);
  int last = 0;
  for (int i = 0; i < count; i++) {
    /* Text can be marked as UTF-8 or not and have the same letters: two to R, and one to a reader. */
    if (!last || strcmp(CHAR(all[last - 1].text), CHAR(all[i].text))) all[last++].text = all[i].text;
    becomes[all[i].was] = last;
  }
  becomes[0] = NA_INTEGER;
  SEXP levels = PROTECT(Rf_allocVector(STRSXP, last));
  for (int i = 0; i < last; i++) SET_STRING_ELT(levels, i, all[i].text);
  UNPROTECT(1);
  return levels;
}

/* The numbers of `count` cores as those of one list, in the order of the letters: the texts of that
 * list, or NULL where there are none, or too many, or one that is not UTF-8. */
static SEXP one_list(numbering *w, int count, int here) {
  texts *all = &w->met[MOST];
  for (int c = 0; c < count; c++) {
    w->becomes[c] = (int *) R_alloc((size_t) w->met[c].count + 1, sizeof(int));
    w->becomes[c][0] = 0;
    for (int i = 0; i < w->met[c].count; i++) {
      if (!(w->becomes[c][i + 1] = told_apart(all, w->met[c].found[i])) || all->count > w->most) return R_NilValue;
    }
  }
  if (!all->count) return R_NilValue;
  int *becomes = (int *) R_alloc((size_t) all->count + 1, sizeof(int));
  SEXP levels = in_letters_order(all->found, all->count, here, becomes);
  for (int c = 0; levels != R_NilValue && c < count; c++) {
    for (int i = 0; i <= w->met[c].count; i++) w->becomes[c][i] = becomes[w->becomes[c][i]];
  }
  return levels;
}

typedef struct {
  SEXP column;
  int most, here;
  numbering *w;
} listing;

static SEXP text_by_number(void *given) {
  listing *l = (listing *) given;
  numbering *w = l->w;
  R_xlen_t n = XLENGTH(l->column);
  SEXP codes = PROTECT(Rf_allocVector(INTSXP, n));
  w->text = STRING_PTR_RO(l->column);
  w->missing = NA_STRING;
  w->code = INTEGER(codes);
  w->most = l->most;
  int count = over_rows(n, number_texts, w);
  SEXP levels = PROTECT(w->stopped ? R_NilValue : one_list(w, count, l->here));
  if (levels != R_NilValue) {
    over_rows(n, number_again, w);
    Rf_setAttrib(codes, R_LevelsSymbol, levels);
  }
  UNPROTECT(2);
  return levels == R_NilValue ? R_NilValue : codes;
}

static void forget_all(void *given) {
  numbering *w = ((listing *) given)->w;
  for (int i = 0; i <= MOST; i++) forget(&w->met[i]);
}

typedef struct {
  const int *from, *becomes;
  int *to;
} renumbering;

static void renumber(void *given, R_xlen_t from, R_xlen_t to, int which) {
  renumbering *r = (renumbering *) given;
  for (R_xlen_t i = from; i < to; i++) r->to[i] = r->from[i] == NA_INTEGER ? NA_INTEGER : r->becomes[r->from[i]];
}

/* A factor's numbers, for its levels in the order of their letters. The reader's own order is one to
 * show them in. */
static SEXP factor_by_number(SEXP column, int most, int here) {
  SEXP levels = Rf_getAttrib(column, R_LevelsSymbol);
  R_xlen_t n = XLENGTH(column), count = XLENGTH(levels);
  if (TYPEOF(column) != INTSXP || TYPEOF(levels) != STRSXP || !count || count > most) return R_NilValue;
  int *becomes = (int *) R_alloc((size_t) count + 1, sizeof(int));
  SEXP ordered = PROTECT(in_letters_order(STRING_PTR_RO(levels), (int) count, here, becomes)), codes = R_NilValue;
  if (ordered != R_NilValue) {
    codes = PROTECT(Rf_allocVector(INTSXP, n));
    renumbering r = {INTEGER_RO(column), becomes, INTEGER(codes)};
    over_rows(n, renumber, &r);
    Rf_setAttrib(codes, R_LevelsSymbol, ordered);
    UNPROTECT(1);
  }
  UNPROTECT(1);
  return codes;
}

typedef struct {
  const SEXP *text;
  int here, other;
} reading;

static void read_all(void *given, R_xlen_t from, R_xlen_t to, int which) {
  reading *r = (reading *) given;
  SEXP last = NULL;
  for (R_xlen_t i = from; i < to; i++) {
    if (r->text[i] == last) continue;
    last = r->text[i];
    if (as_it_is(last, r->here)) continue;
    __atomic_store_n(&r->other, 1, __ATOMIC_RELAXED);
    return;
  }
}

/* Each column, text or a factor, as it is handed over: by number, as whole numbers whose `levels` are
 * the texts in the order of their letters, where it has no more of them than `most` says for it; as
 * it is, where its text is UTF-8; and NULL for one that is left to R. */
SEXP god_text(SEXP columns, SEXP most, SEXP utf8) {
  int k = (int) XLENGTH(columns), here = Rf_asLogical(utf8) == 1;
  SEXP out = PROTECT(Rf_allocVector(VECSXP, k));
  for (int c = 0; c < k; c++) {
    SEXP column = VECTOR_ELT(columns, c), found = R_NilValue;
    int text = TYPEOF(column) == STRSXP, limit = INTEGER_RO(most)[c];
    if (limit > 0 && text) {
      numbering w;
      memset(&w, 0, sizeof w);
      listing l = {column, limit, here, &w};
      found = R_ExecWithCleanup(text_by_number, &l, forget_all, &l);
    } else if (limit > 0) {
      found = factor_by_number(column, limit, here);
    }
    if (found == R_NilValue && text) {
      reading r = {STRING_PTR_RO(column), here, 0};
      over_rows(XLENGTH(column), read_all, &r);
      if (!r.other) found = column;
    }
    SET_VECTOR_ELT(out, c, found);
  }
  UNPROTECT(1);
  return out;
}

/* -- whether a table stands in an order -------------------------------------------------------- */

/* One of the columns a `sort` goes by. `level` says of each row whether it and the next are level on
 * those before it, and is there where it is not the only one. `least` is how far apart two values
 * have to be for DuckDB to tell them apart: it holds a day whole, and a time to the microsecond. */
typedef struct {
  SEXPTYPE type;
  const void *held;
  const int *becomes;
  int down, here, stopped;
  double least;
  unsigned char *level;
} along;

/* How a text stands to the next: below nought before it, nought level, and 2 where that cannot be said. */
static int beside(SEXP a, SEXP b, int here) {
  if (a == NA_STRING || b == NA_STRING) return 2;
  if (a == b) return 0;
  if (!as_it_is(a, here) || !as_it_is(b, here)) return 2;
  int way = strcmp(CHAR(a), CHAR(b));
  return way < 0 ? -1 : way > 0;
}

/* Two rows are asked whether they are level only where neither is out of its place, so that both have
 * a value. */
#define EACH_PAIR(OUT, SAME)                                                        \
  if (level) for (R_xlen_t r = i; r < end; r++) {                                    \
    if (!level[r]) continue;                                                         \
    if (OUT) out = 1;                                                                \
    else level[r] = (SAME);                                                          \
  } else for (R_xlen_t r = i; r < end; r++) out |= (OUT)

/* Look along a stretch of rows for one that stands before a row it belongs after, or with nothing
 * in it. A table in another order has one near its beginning. */
static void look_along(void *given, R_xlen_t from, R_xlen_t to, int which) {
  along *l = (along *) given;
  unsigned char *level = l->level;
  const int *whole = (const int *) l->held, *becomes = l->becomes, down = l->down;
  const double *part = (const double *) l->held, least = l->least;
  const SEXP *text = (const SEXP *) l->held;
  for (R_xlen_t i = from, end; i < to && !__atomic_load_n(&l->stopped, __ATOMIC_RELAXED); i = end) {
    end = to - i > 1024 ? i + 1024 : to;
    int out = 0;
    if (l->type == REALSXP) {
      if (down) { EACH_PAIR(!(part[r] >= part[r + 1]) || (level && part[r] != part[r + 1] && part[r] - part[r + 1] < least), part[r] == part[r + 1]); }
      else { EACH_PAIR(!(part[r] <= part[r + 1]) || (level && part[r] != part[r + 1] && part[r + 1] - part[r] < least), part[r] == part[r + 1]); }
    } else if (l->type == STRSXP) {
      EACH_PAIR((down ? -1 : 1) * beside(text[r], text[r + 1], l->here) > 0 || beside(text[r], text[r + 1], l->here) == 2, beside(text[r], text[r + 1], l->here) == 0);
    } else if (becomes) {
      EACH_PAIR(whole[r] == NA_INTEGER || whole[r + 1] == NA_INTEGER || (down ? becomes[whole[r]] < becomes[whole[r + 1]] : becomes[whole[r]] > becomes[whole[r + 1]]),
                becomes[whole[r]] == becomes[whole[r + 1]]);
    } else if (down) {
      EACH_PAIR((whole[r] < whole[r + 1]) | (whole[r + 1] == NA_INTEGER), whole[r] == whole[r + 1]);
    } else {
      EACH_PAIR((whole[r] > whole[r + 1]) | (whole[r] == NA_INTEGER), whole[r] == whole[r + 1]);
    }
    if (out) __atomic_store_n(&l->stopped, 1, __ATOMIC_RELAXED);
  }
}

/* Whether every row stands where a `sort` by these columns would put it, each `down` or not. No,
 * where a value is missing. */
SEXP god_sorted(SEXP columns, SEXP down, SEXP utf8) {
  int k = (int) XLENGTH(columns), here = Rf_asLogical(utf8) == 1, stands = 1;
  R_xlen_t n = XLENGTH(VECTOR_ELT(columns, 0));
  unsigned char *level = NULL;
  if (k > 1) {
    level = (unsigned char *) R_alloc((size_t) n + 1, 1);
    memset(level, 1, (size_t) n + 1);
  }
  for (int c = 0; c < k && stands && n > 1; c++) {
    SEXP column = VECTOR_ELT(columns, c), levels = Rf_getAttrib(column, R_LevelsSymbol);
    along l = {TYPEOF(column), NULL, NULL, LOGICAL_RO(down)[c], here, 0, Rf_inherits(column, "Date") ? 1 : Rf_inherits(column, "POSIXct") ? 1e-6 : 0, level};
    if (Rf_isFactor(column)) {
      int *becomes = (int *) R_alloc((size_t) XLENGTH(levels) + 1, sizeof(int));
      if (in_letters_order(STRING_PTR_RO(levels), (int) XLENGTH(levels), here, becomes) == R_NilValue) return Rf_ScalarLogical(0);
      l.becomes = becomes;
    }
    switch (l.type) {
    case LGLSXP: l.held = LOGICAL_RO(column); break;
    case INTSXP: l.held = INTEGER_RO(column); break;
    case REALSXP: l.held = REAL_RO(column); break;
    case STRSXP: l.held = STRING_PTR_RO(column); break;
    default: return Rf_ScalarLogical(0);
    }
    over_rows(n - 1, look_along, &l);
    stands = !l.stopped;
  }
  return Rf_ScalarLogical(stands);
}

/* -- a table as several ------------------------------------------------------------------------ */

/* DuckDB reads one data frame on one core until it passes a million rows. A window is a vector that
 * shows some rows of another and copies none: R keeps the other alive, and the address is taken
 * here, so a thread of DuckDB's reads memory and never asks R. */
typedef struct {
  const void *at;
  R_xlen_t rows;
} window;

static R_altrep_class_t window_logical, window_integer, window_real, window_text;

static window *shown(SEXP x) { return (window *) RAW(R_altrep_data2(x)); }

static R_xlen_t window_length(SEXP x) { return shown(x)->rows; }

static void *window_dataptr(SEXP x, Rboolean writable) { return (void *) shown(x)->at; }

static const void *window_dataptr_or_null(SEXP x) { return shown(x)->at; }

static SEXP window_text_elt(SEXP x, R_xlen_t i) { return ((const SEXP *) shown(x)->at)[i]; }

/* What makes a column a date, a factor, a time in some zone or a length of time. */
static void as_kept(SEXP out, SEXP column) {
  SEXP says[] = {R_ClassSymbol, R_LevelsSymbol, Rf_install("units"), Rf_install("tzone")};
  for (int i = 0; i < 4; i++) {
    SEXP value = Rf_getAttrib(column, says[i]);
    if (value != R_NilValue) Rf_setAttrib(out, says[i], value);
  }
}

static SEXP window_onto(SEXP whole, const void *address, R_xlen_t from, R_xlen_t rows) {
  R_altrep_class_t kind;
  size_t wide;
  switch (TYPEOF(whole)) {
  case LGLSXP: kind = window_logical; wide = sizeof(int); break;
  case INTSXP: kind = window_integer; wide = sizeof(int); break;
  case REALSXP: kind = window_real; wide = sizeof(double); break;
  default: kind = window_text; wide = sizeof(SEXP); break;
  }
  SEXP held = PROTECT(Rf_allocVector(RAWSXP, sizeof(window)));
  window *w = (window *) RAW(held);
  w->at = (const char *) address + (size_t) from * wide;
  w->rows = rows;
  SEXP out = PROTECT(R_new_altrep(kind, whole, held));
  /* What says how a column is read. A name on each value, which a column can carry, is not. */
  as_kept(out, whole);
  UNPROTECT(2);
  return out;
}

static SEXP data_frame(SEXP columns, SEXP names, R_xlen_t rows) {
  Rf_setAttrib(columns, R_NamesSymbol, names);
  SEXP numbered = PROTECT(Rf_allocVector(INTSXP, 2));
  INTEGER(numbered)[0] = NA_INTEGER;
  INTEGER(numbered)[1] = (int) -rows;
  Rf_setAttrib(columns, R_RowNamesSymbol, numbered);
  SEXP class = PROTECT(Rf_mkString("data.frame"));
  Rf_setAttrib(columns, R_ClassSymbol, class);
  UNPROTECT(2);
  return columns;
}

static void numbers(void *given, R_xlen_t from, R_xlen_t to, int which) {
  int *place = (int *) given;
  for (R_xlen_t i = from; i < to; i++) place[i] = (int) i + 1;
}

/* `columns` in `count` data frames of about the same number of rows, and with them a last column of
 * each row's place where `numbered`. `names` are the names of the columns, that one's too. */
SEXP god_parts(SEXP columns, SEXP names, SEXP rows, SEXP count, SEXP numbered) {
  int k = (int) XLENGTH(columns), parts = Rf_asInteger(count), places = Rf_asLogical(numbered);
  R_xlen_t n = (R_xlen_t) Rf_asReal(rows);
  SEXP held = PROTECT(Rf_allocVector(VECSXP, k + (places ? 1 : 0)));
  for (int c = 0; c < k; c++) SET_VECTOR_ELT(held, c, VECTOR_ELT(columns, c));
  if (places) {
    SEXP place = Rf_allocVector(INTSXP, n);
    SET_VECTOR_ELT(held, k++, place);
    over_rows(n, numbers, INTEGER(place));
  }
  SEXP out = PROTECT(Rf_allocVector(VECSXP, parts));
  if (parts == 1) {
    SET_VECTOR_ELT(out, 0, data_frame(held, names, n));
    UNPROTECT(2);
    return out;
  }
  const void **address = (const void **) R_alloc((size_t) k, sizeof(void *));
  for (int c = 0; c < k; c++) {
    SEXP column = VECTOR_ELT(held, c);
    switch (TYPEOF(column)) {
    case LGLSXP: address[c] = LOGICAL_RO(column); break;
    case INTSXP: address[c] = INTEGER_RO(column); break;
    case REALSXP: address[c] = REAL_RO(column); break;
    case STRSXP: address[c] = STRING_PTR_RO(column); break;
    default: Rf_error("a column of this kind is handed over whole");
    }
  }
  for (int p = 0; p < parts; p++) {
    R_xlen_t from = n * p / parts, to = n * (p + 1) / parts;
    SEXP part = Rf_allocVector(VECSXP, k);
    SET_VECTOR_ELT(out, p, part);
    for (int c = 0; c < k; c++) SET_VECTOR_ELT(part, c, window_onto(VECTOR_ELT(held, c), address[c], from, to - from));
    data_frame(part, names, to - from);
  }
  UNPROTECT(2);
  return out;
}

/* -- the rows of an answer --------------------------------------------------------------------- */

/* A row's place in its table counted from 0, and `size` for a row that has none, which so comes
 * last. A place is counted from 1 in R, and `NA` is far below that. */
static unsigned counted(int place, unsigned size) {
  unsigned at = (unsigned) place - 1u;
  return at < size ? at : size;
}

typedef struct {
  const int *place;
  unsigned size;
  int *where, *order;
  R_xlen_t rows[MOST], first[MOST];
} placing;

static void put_down(void *given, R_xlen_t from, R_xlen_t to, int which) {
  placing *p = (placing *) given;
  for (R_xlen_t i = from; i < to; i++) {
    unsigned at = counted(p->place[i], p->size);
    __atomic_store_n(&p->where[at], (int) i + 1, __ATOMIC_RELAXED);
  }
}

static void count_up(void *given, R_xlen_t from, R_xlen_t to, int which) {
  placing *p = (placing *) given;
  R_xlen_t found = 0;
  for (R_xlen_t i = from; i < to; i++) found += p->where[i] != 0;
  p->rows[which] = found;
}

static void pick_up(void *given, R_xlen_t from, R_xlen_t to, int which) {
  placing *p = (placing *) given;
  int *order = p->order + p->first[which];
  for (R_xlen_t i = from; i < to; i++) if (p->where[i]) *order++ = p->where[i];
}

/* The order of `n` rows by a place no two of them share. Whether two did is found on the way: each
 * row is put down at its place, and then fewer are there than were put down. */
static int by_one_place(int *order, const int *place, unsigned size, R_xlen_t n) {
  placing p;
  p.place = place;
  p.size = size;
  p.order = order;
  p.where = (int *) calloc((size_t) size + 1, sizeof(int));
  if (!p.where) return 0;
  over_rows(n, put_down, &p);
  int count = over_rows((R_xlen_t) size + 1, count_up, &p);
  R_xlen_t found = 0;
  for (int i = 0; i < count; i++) {
    p.first[i] = found;
    found += p.rows[i];
  }
  if (found == n) over_rows((R_xlen_t) size + 1, pick_up, &p);
  free(p.where);
  return found == n;
}

/* The order of rows by several places, the first counting most: once through the rows for each, from
 * the last to the first, and rows that share a place keep the order they had. */
static int by_places(int *order, const int **place, const unsigned *size, int k, R_xlen_t n) {
  unsigned most = 0;
  for (int c = 0; c < k; c++) if (size[c] > most) most = size[c];
  int *count = (int *) malloc(((size_t) most + 2) * sizeof(int)), *from = (int *) malloc((size_t) n * sizeof(int));
  int able = count && from;
  if (able) for (R_xlen_t i = 0; i < n; i++) order[i] = (int) i + 1;
  for (int c = k - 1; able && c >= 0; c--) {
    memcpy(from, order, (size_t) n * sizeof(int));
    memset(count, 0, ((size_t) size[c] + 2) * sizeof(int));
    for (R_xlen_t i = 0; i < n; i++) count[counted(place[c][i], size[c]) + 1]++;
    for (unsigned j = 0; j <= size[c]; j++) count[j + 1] += count[j];
    for (R_xlen_t i = 0; i < n; i++) order[count[counted(place[c][from[i] - 1], size[c])]++] = from[i];
  }
  free(count);
  free(from);
  return able;
}

static int stand_in_order(const int **place, const unsigned *size, int k, R_xlen_t n) {
  for (R_xlen_t i = 1; i < n; i++) {
    for (int c = 0; c < k; c++) {
      unsigned before = counted(place[c][i - 1], size[c]), here = counted(place[c][i], size[c]);
      if (before < here) break;
      if (before > here) return 0;
    }
  }
  return 1;
}

typedef struct {
  const int *from, *at;
  int *to;
} gathering;

static void gather(void *given, R_xlen_t from, R_xlen_t to, int which) {
  gathering *g = (gathering *) given;
  for (R_xlen_t i = from; i < to; i++) g->to[i] = g->from[g->at[i] - 1];
}

/* What the places in an answer say. `places` holds a column of them for each table that gave rows,
 * the first table's first, and `rows` is how many rows each of those tables has. Where `sort`, the
 * rows arrived in any order, and it is by their places that they stand: the first table's, then the
 * next one's.
 *
 * Gives back the order of the rows, NULL where they stand in it already; each column of places, in
 * that order; and for each whether it is every row of its table where it was. */
SEXP god_places(SEXP places, SEXP rows, SEXP sort) {
  int k = (int) XLENGTH(places);
  R_xlen_t n = k ? XLENGTH(VECTOR_ELT(places, 0)) : 0;
  const int **place = (const int **) R_alloc((size_t) k, sizeof(int *));
  unsigned *size = (unsigned *) R_alloc((size_t) k, sizeof(unsigned));
  for (int c = 0; c < k; c++) {
    place[c] = INTEGER_RO(VECTOR_ELT(places, c));
    size[c] = (unsigned) INTEGER_RO(rows)[c];
  }
  SEXP out = PROTECT(Rf_allocVector(VECSXP, 3)), ordered = places;
  if (Rf_asLogical(sort) && !stand_in_order(place, size, k, n)) {
    SEXP order = Rf_allocVector(INTSXP, n);
    SET_VECTOR_ELT(out, 0, order);
    int *at = INTEGER(order);
    if (!by_one_place(at, place[0], size[0], n) && !by_places(at, place, size, k, n)) Rf_error("no memory left to put the rows in order");
    ordered = PROTECT(Rf_allocVector(VECSXP, k));
    for (int c = 0; c < k; c++) {
      SEXP column = Rf_allocVector(INTSXP, n);
      SET_VECTOR_ELT(ordered, c, column);
      gathering g = {place[c], at, INTEGER(column)};
      over_rows(n, gather, &g);
      place[c] = INTEGER_RO(column);
    }
    UNPROTECT(1);
  }
  SET_VECTOR_ELT(out, 1, ordered);
  SEXP whole = Rf_allocVector(LGLSXP, k);
  SET_VECTOR_ELT(out, 2, whole);
  for (int c = 0; c < k; c++) {
    int is = n == (R_xlen_t) size[c];
    for (R_xlen_t i = 0; is && i < n; i++) is = place[c][i] == (int) i + 1;
    LOGICAL(whole)[c] = is;
  }
  UNPROTECT(1);
  return out;
}

typedef struct {
  int k;
  const void **from;
  void **to;
  R_xlen_t *size;
  int *wide;
  double missing;
  const int *at;
} picking;

static void pick_rows(void *given, R_xlen_t from, R_xlen_t to, int which) {
  picking *p = (picking *) given;
  for (int c = 0; c < p->k; c++) {
    unsigned size = (unsigned) p->size[c];
    if (p->wide[c]) {
      const double *f = (const double *) p->from[c];
      double *t = (double *) p->to[c];
      for (R_xlen_t i = from; i < to; i++) {
        unsigned at = (unsigned) p->at[i] - 1u;
        t[i] = at < size ? f[at] : p->missing;
      }
    } else {
      const int *f = (const int *) p->from[c];
      int *t = (int *) p->to[c];
      for (R_xlen_t i = from; i < to; i++) {
        unsigned at = (unsigned) p->at[i] - 1u;
        t[i] = at < size ? f[at] : NA_INTEGER;
      }
    }
  }
}

typedef struct {
  const SEXP *from;
  SEXP *to;
  unsigned size;
  SEXP missing;
  const int *at;
} fetching;

static void fetch(void *given, R_xlen_t from, R_xlen_t to, int which) {
  fetching *f = (fetching *) given;
  for (R_xlen_t i = from; i < to; i++) {
    unsigned at = (unsigned) f->at[i] - 1u;
    f->to[i] = at < f->size ? f->from[at] : f->missing;
  }
}

/* Each column at the places in `at`, with `NA` where there is none. NULL stands for a column of
 * another kind, and for text that is not in memory: R's own `[` picks those.
 *
 * Only R's own thread may write text. What took it the time was to find each text at a place
 * anywhere in the column, so the others do that first, and R writes them down one after another. */
SEXP god_pick(SEXP columns, SEXP at) {
  int k = (int) XLENGTH(columns);
  R_xlen_t n = XLENGTH(at);
  SEXP out = PROTECT(Rf_allocVector(VECSXP, k));
  const SEXP **text = (const SEXP **) R_alloc((size_t) k, sizeof(SEXP *));
  picking p;
  memset(&p, 0, sizeof p);
  p.from = (const void **) R_alloc((size_t) k, sizeof(void *));
  p.to = (void **) R_alloc((size_t) k, sizeof(void *));
  p.size = (R_xlen_t *) R_alloc((size_t) k, sizeof(R_xlen_t));
  p.wide = (int *) R_alloc((size_t) k, sizeof(int));
  p.missing = NA_REAL;
  p.at = INTEGER_RO(at);
  for (int c = 0; c < k; c++) {
    SEXP column = VECTOR_ELT(columns, c);
    const void *from;
    text[c] = NULL;
    switch (TYPEOF(column)) {
    case LGLSXP: from = LOGICAL_RO(column); break;
    case INTSXP: from = INTEGER_RO(column); break;
    case REALSXP: from = REAL_RO(column); break;
    case STRSXP: from = DATAPTR_OR_NULL(column); break;
    default: from = NULL; break;
    }
    if (!from) continue;
    SEXP picked = Rf_allocVector(TYPEOF(column), n);
    SET_VECTOR_ELT(out, c, picked);
    as_kept(picked, column);
    if (TYPEOF(column) == STRSXP) {
      text[c] = (const SEXP *) from;
      continue;
    }
    p.from[p.k] = from;
    p.wide[p.k] = TYPEOF(column) == REALSXP;
    p.to[p.k] = TYPEOF(column) == REALSXP ? (void *) REAL(picked) : TYPEOF(column) == INTSXP ? (void *) INTEGER(picked) : (void *) LOGICAL(picked);
    p.size[p.k++] = XLENGTH(column);
  }
  if (p.k) over_rows(n, pick_rows, &p);
  SEXP *found = NULL;
  for (int c = 0; c < k; c++) {
    if (!text[c]) continue;
    if (!found) found = (SEXP *) malloc(((size_t) n + 1) * sizeof(SEXP));
    if (!found) Rf_error("no memory left to pick text");
    fetching f = {text[c], found, (unsigned) XLENGTH(VECTOR_ELT(columns, c)), NA_STRING, p.at};
    over_rows(n, fetch, &f);
    SEXP picked = VECTOR_ELT(out, c);
    for (R_xlen_t i = 0; i < n; i++) SET_STRING_ELT(picked, i, found[i]);
  }
  free(found);
  UNPROTECT(1);
  return out;
}

/* --------------------------------------------------------------------------------------------- */

static const R_CallMethodDef calls[] = {
  {"god_engine", (DL_FUNC) &god_engine, 3},
  {"god_factors", (DL_FUNC) &god_factors, 1},
  {"god_sorted", (DL_FUNC) &god_sorted, 3},
  {"god_text", (DL_FUNC) &god_text, 3},
  {"god_parts", (DL_FUNC) &god_parts, 5},
  {"god_places", (DL_FUNC) &god_places, 3},
  {"god_pick", (DL_FUNC) &god_pick, 2},
  {NULL, NULL, 0}
};

void R_init_god(DllInfo *dll) {
  R_registerRoutines(dll, NULL, calls, NULL, NULL);
  R_useDynamicSymbols(dll, FALSE);
  R_forceSymbols(dll, TRUE);
  window_logical = R_make_altlogical_class("window_logical", "god", dll);
  window_integer = R_make_altinteger_class("window_integer", "god", dll);
  window_real = R_make_altreal_class("window_real", "god", dll);
  window_text = R_make_altstring_class("window_text", "god", dll);
  R_altrep_class_t windows[] = {window_logical, window_integer, window_real, window_text};
  for (int i = 0; i < 4; i++) {
    R_set_altrep_Length_method(windows[i], window_length);
    R_set_altvec_Dataptr_method(windows[i], window_dataptr);
    R_set_altvec_Dataptr_or_null_method(windows[i], window_dataptr_or_null);
  }
  R_set_altstring_Elt_method(window_text, window_text_elt);
}
