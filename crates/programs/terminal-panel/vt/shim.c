// Minimal bridge between Rust and libghostty-vt: creates the terminal, feeds it
// bytes, resizes it and dumps the screen into a flat grid of cells.
#include <ghostty/vt.h>
#include <stdlib.h>
#include <string.h>

typedef struct {
  uint32_t cp[8];   // the grapheme's codepoints, up to 8
  uint32_t fg;      // 0xRRGGBB
  uint32_t bg;
  uint16_t flags;   // GHOSTTY_STYLE_FLAG_* and the underline (bits 8-10)
  uint8_t len;      // codepoints in cp, 0 if empty
  uint8_t has_fg;
  uint8_t has_bg;
  uint8_t wide;     // GhosttyCellWide
  uint8_t selected;
  uint8_t pad;
} MzCell;

typedef struct {
  uint16_t x, y;
  uint8_t visible;
  uint8_t style;    // GhosttyCursorStyle
  uint8_t blinking;
  uint32_t fg, bg;  // default colors
} MzInfo;

typedef void (*MzWriteFn)(void* ud, const uint8_t* data, size_t len);

typedef struct {
  GhosttyTerminal t;
  GhosttyRenderState rs;
  GhosttyRenderStateRowIterator it;
  GhosttyRenderStateRowCells cells;
  GhosttySelectionGesture gesture;
  GhosttySelectionGestureEvent press, drag, release, tick;
  GhosttySearch search;  // NULL until the first search
  GhosttyRenderStateImageIterator images;
  MzWriteFn write;
  void* ud;
  // The OSC sequences libghostty-vt does not implement, since the last
  // mz_take_unknown: each as its length (2 bytes, native order) and its
  // bytes. Those that do not fit are dropped.
  uint8_t unknown[8192];
  size_t unknown_len;
} Mz;

static uint32_t pack(GhosttyColorRgb c) { return ((uint32_t)c.r << 16) | ((uint32_t)c.g << 8) | c.b; }

static void on_write_pty(GhosttyTerminal t, void* ud, const uint8_t* d, size_t n) {
  (void)t;
  Mz* m = ud;
  if (m->write) m->write(m->ud, d, n);
}

void mz_set_colors(Mz* m, uint32_t fg, uint32_t bg);

// The longest unknown sequence kept: the Program Resume Protocol (OSC 7577)
// needs 2048 bytes, which libghostty-vt keeps without allocating.
#define UNKNOWN_MAX 2048

static void on_unknown(GhosttyTerminal t, void* ud, const GhosttyTerminalUnknownSequence* s) {
  (void)t;
  Mz* m = ud;
  if (s->tag != GHOSTTY_TERMINAL_UNKNOWN_SEQUENCE_OSC || s->value.osc.truncated) return;
  size_t n = s->value.osc.content.len;
  if (n > UNKNOWN_MAX || m->unknown_len + 2 + n > sizeof m->unknown) return;
  uint16_t length = (uint16_t)n;
  memcpy(m->unknown + m->unknown_len, &length, 2);
  memcpy(m->unknown + m->unknown_len + 2, s->value.osc.content.ptr, n);
  m->unknown_len += 2 + n;
}

// Copies the unknown sequences kept into out (each as its length, 2 bytes in
// native order, and its bytes) and forgets them. Returns the bytes copied,
// all of them if cap is at least sizeof unknown.
size_t mz_take_unknown(Mz* m, uint8_t* out, size_t cap) {
  size_t n = m->unknown_len < cap ? m->unknown_len : cap;
  memcpy(out, m->unknown, n);
  m->unknown_len = 0;
  return n;
}

Mz* mz_new(uint16_t cols, uint16_t rows, uint32_t fg, uint32_t bg, MzWriteFn write, void* ud) {
  Mz* m = calloc(1, sizeof(Mz));
  if (!m) return NULL;
  m->write = write;
  m->ud = ud;
  if (ghostty_terminal_new(NULL, &m->t, cols, rows) != GHOSTTY_SUCCESS) { free(m); return NULL; }
  ghostty_render_state_new(NULL, &m->rs);
  ghostty_render_state_row_iterator_new(NULL, &m->it);
  ghostty_render_state_row_cells_new(NULL, &m->cells);
  ghostty_selection_gesture_new(NULL, &m->gesture);
  ghostty_selection_gesture_event_new(NULL, &m->press, GHOSTTY_SELECTION_GESTURE_EVENT_TYPE_PRESS);
  ghostty_selection_gesture_event_new(NULL, &m->drag, GHOSTTY_SELECTION_GESTURE_EVENT_TYPE_DRAG);
  ghostty_selection_gesture_event_new(NULL, &m->release, GHOSTTY_SELECTION_GESTURE_EVENT_TYPE_RELEASE);
  ghostty_selection_gesture_event_new(NULL, &m->tick, GHOSTTY_SELECTION_GESTURE_EVENT_TYPE_AUTOSCROLL_TICK);
  ghostty_render_state_image_iterator_new(NULL, &m->images);
  // Double and triple clicks: within half a second and a few pixels.
  uint64_t interval = 500000000;
  double distance = 8.0;
  ghostty_selection_gesture_event_set(m->press, GHOSTTY_SELECTION_GESTURE_EVENT_OPT_REPEAT_INTERVAL_NS, &interval);
  ghostty_selection_gesture_event_set(m->press, GHOSTTY_SELECTION_GESTURE_EVENT_OPT_REPEAT_DISTANCE, &distance);
  ghostty_terminal_set(m->t, GHOSTTY_TERMINAL_OPT_USERDATA, m);
  ghostty_terminal_set(m->t, GHOSTTY_TERMINAL_OPT_WRITE_PTY, (const void*)on_write_pty);
  size_t unknown_max = UNKNOWN_MAX;
  ghostty_terminal_set(m->t, GHOSTTY_TERMINAL_OPT_UNKNOWN_SEQUENCE, (const void*)on_unknown);
  ghostty_terminal_set(m->t, GHOSTTY_TERMINAL_OPT_UNKNOWN_MAX_BYTES, &unknown_max);
  mz_set_colors(m, fg, bg);
  // Graphemes as one character (emoji with a skin tone, flags), also after
  // a reset; programs may turn it off.
  GhosttyTerminalModeConfig graphemes = {.mode = GHOSTTY_MODE_GRAPHEME_CLUSTER, .value = true};
  ghostty_terminal_set(m->t, GHOSTTY_TERMINAL_OPT_MODE_DEFAULT, &graphemes);
  ghostty_terminal_set(m->t, GHOSTTY_TERMINAL_OPT_MODE, &graphemes);
  // Images may also come in files and shared memory (what kitty's icat
  // uses on the same machine).
  bool yes = true;
  ghostty_terminal_set(m->t, GHOSTTY_TERMINAL_OPT_KITTY_IMAGE_MEDIUM_FILE, &yes);
  // Temporary files only from the temporary directory.
  const char* tmp = getenv("TMPDIR");
  if (!tmp || !*tmp) tmp = "/tmp";
  GhosttyString tmpdir = {.ptr = (const uint8_t*)tmp, .len = strlen(tmp)};
  ghostty_terminal_set(m->t, GHOSTTY_TERMINAL_OPT_KITTY_IMAGE_MEDIUM_TEMP_FILE, &tmpdir);
  ghostty_terminal_set(m->t, GHOSTTY_TERMINAL_OPT_KITTY_IMAGE_MEDIUM_SHARED_MEM, &yes);
  return m;
}

// The default foreground and background (what OSC 10 and 11 report).
void mz_set_colors(Mz* m, uint32_t fg, uint32_t bg) {
  GhosttyColorRgb f = {fg >> 16, (fg >> 8) & 0xff, fg & 0xff};
  GhosttyColorRgb b = {bg >> 16, (bg >> 8) & 0xff, bg & 0xff};
  ghostty_terminal_set(m->t, GHOSTTY_TERMINAL_OPT_COLOR_FOREGROUND, &f);
  ghostty_terminal_set(m->t, GHOSTTY_TERMINAL_OPT_COLOR_BACKGROUND, &b);
}

void mz_write(Mz* m, const uint8_t* d, size_t n) { ghostty_terminal_vt_write(m->t, d, n); }

void mz_resize(Mz* m, uint16_t cols, uint16_t rows, uint32_t cw, uint32_t ch) {
  ghostty_terminal_resize(m->t, cols, rows, cw, ch);
}

// Dumps the visible screen into out[rows*cols]. Returns 0 on success.
int mz_snapshot(Mz* m, MzCell* out, uint16_t cols, uint16_t rows, MzInfo* info) {
  if (ghostty_render_state_update(m->rs, m->t) != GHOSTTY_SUCCESS) return 1;
  GhosttyRenderStateColors colors = GHOSTTY_INIT_SIZED(GhosttyRenderStateColors);
  ghostty_render_state_get(m->rs, GHOSTTY_RENDER_STATE_DATA_COLORS, &colors);
  GhosttyRenderStateCursor cur = GHOSTTY_INIT_SIZED(GhosttyRenderStateCursor);
  ghostty_render_state_get(m->rs, GHOSTTY_RENDER_STATE_DATA_CURSOR, &cur);
  info->fg = pack(colors.foreground);
  info->bg = pack(colors.background);
  info->visible = cur.visible && cur.viewport_has_value;
  info->x = cur.viewport_x;
  info->y = cur.viewport_y;
  info->style = cur.visual_style;
  info->blinking = cur.blinking;

  memset(out, 0, sizeof(MzCell) * cols * rows);
  ghostty_render_state_get(m->rs, GHOSTTY_RENDER_STATE_DATA_ROW_ITERATOR, &m->it);
  uint16_t y = 0;
  while (ghostty_render_state_row_iterator_next(m->it) && y < rows) {
    ghostty_render_state_row_get(m->it, GHOSTTY_RENDER_STATE_ROW_DATA_CELLS, &m->cells);
    uint16_t x = 0;
    while (ghostty_render_state_row_cells_next(m->cells) && x < cols) {
      MzCell* c = &out[y * cols + x];
      uint32_t glen = 0;
      ghostty_render_state_row_cells_get(m->cells, GHOSTTY_RENDER_STATE_ROW_CELLS_DATA_GRAPHEMES_LEN, &glen);
      if (glen > 0) {
        uint32_t cps[16];
        GhosttyCodepointBuffer g = {.ptr = cps, .cap = 16};
        ghostty_render_state_row_cells_get(m->cells, GHOSTTY_RENDER_STATE_ROW_CELLS_DATA_GRAPHEMES_BUF, &g);
        c->len = glen < 8 ? glen : 8;
        for (int i = 0; i < c->len; i++) c->cp[i] = cps[i];
      }
      GhosttyCell raw = 0;
      if (ghostty_render_state_row_cells_get(m->cells, GHOSTTY_RENDER_STATE_ROW_CELLS_DATA_RAW, &raw) == GHOSTTY_SUCCESS) {
        GhosttyCellWide wide = GHOSTTY_CELL_WIDE_NARROW;
        ghostty_cell_get(raw, GHOSTTY_CELL_DATA_WIDE, &wide);
        c->wide = wide;
      }
      bool selected = false;
      ghostty_render_state_row_cells_get(m->cells, GHOSTTY_RENDER_STATE_ROW_CELLS_DATA_SELECTED, &selected);
      c->selected = selected;
      GhosttyStyle st;
      ghostty_render_state_row_cells_get(m->cells, GHOSTTY_RENDER_STATE_ROW_CELLS_DATA_STYLE, &st);
      c->flags = st.flags;
      GhosttyColorRgb rgb;
      if (ghostty_render_state_row_cells_get(m->cells, GHOSTTY_RENDER_STATE_ROW_CELLS_DATA_FG_COLOR, &rgb) == GHOSTTY_SUCCESS) {
        c->fg = pack(rgb);
        c->has_fg = 1;
      }
      if (ghostty_render_state_row_cells_get(m->cells, GHOSTTY_RENDER_STATE_ROW_CELLS_DATA_BG_COLOR, &rgb) == GHOSTTY_SUCCESS) {
        c->bg = pack(rgb);
        c->has_bg = 1;
      }
      x++;
    }
    y++;
  }
  ghostty_render_state_clean(m->rs);
  return 0;
}

// Copies the title set by the program (OSC 0 or 2) into out, up to cap bytes.
// Returns its full length, 0 if there is none.
size_t mz_title(Mz* m, uint8_t* out, size_t cap) {
  GhosttyString s = {0};
  if (ghostty_terminal_get(m->t, GHOSTTY_TERMINAL_DATA_TITLE, &s) != GHOSTTY_SUCCESS || !s.ptr) return 0;
  memcpy(out, s.ptr, s.len < cap ? s.len : cap);
  return s.len;
}

// Scrolls the viewport by delta rows (up is negative); 0 goes back to the
// bottom.
void mz_scroll(Mz* m, intptr_t delta) {
  GhosttyTerminalScrollViewport s = {0};
  if (delta == 0) {
    s.tag = GHOSTTY_TERMINAL_SCROLL_VIEWPORT_BOTTOM;
  } else {
    s.tag = GHOSTTY_TERMINAL_SCROLL_VIEWPORT_DELTA;
    s.value.delta = delta;
  }
  ghostty_terminal_scroll_viewport(m->t, s);
}

// The scrollback and the screen, in rows: all of them, the first in sight
// and how many are in sight. Returns 0 if it cannot tell.
int mz_scrollbar(Mz* m, uint64_t* total, uint64_t* offset, uint64_t* len) {
  GhosttyTerminalScrollbar s = {0};
  if (ghostty_terminal_get(m->t, GHOSTTY_TERMINAL_DATA_SCROLLBAR, &s) != GHOSTTY_SUCCESS) return 0;
  *total = s.total;
  *offset = s.offset;
  *len = s.len;
  return 1;
}

// Whether the alternate screen (full-screen programs) is active.
int mz_alt_screen(Mz* m) {
  GhosttyTerminalScreen screen = GHOSTTY_TERMINAL_SCREEN_PRIMARY;
  ghostty_terminal_get(m->t, GHOSTTY_TERMINAL_DATA_ACTIVE_SCREEN, &screen);
  return screen == GHOSTTY_TERMINAL_SCREEN_ALTERNATE;
}

// What the program asked of its input: the terminal modes that change how
// keys, focus and pastes are encoded.
typedef struct {
  uint8_t cursor_keys;      // DECCKM (1)
  uint8_t keypad_keys;      // DECNKM (66)
  uint8_t backarrow;        // DECBKM (67)
  uint8_t ignore_keypad_with_numlock;  // 1035
  uint8_t alt_esc_prefix;   // 1036
  uint8_t focus_events;     // 1004
  uint8_t bracketed_paste;  // 2004
  uint8_t kitty_flags;      // Kitty keyboard protocol
} MzModes;

static uint8_t mode(Mz* m, GhosttyMode mode) {
  GhosttyTerminalModeConfig c = {.mode = mode};
  if (ghostty_terminal_get(m->t, GHOSTTY_TERMINAL_DATA_MODE, &c) != GHOSTTY_SUCCESS) return 0;
  return c.value;
}

void mz_modes(Mz* m, MzModes* out) {
  out->cursor_keys = mode(m, GHOSTTY_MODE_CURSOR_KEYS);
  out->keypad_keys = mode(m, GHOSTTY_MODE_KEYPAD_KEYS);
  out->backarrow = mode(m, GHOSTTY_MODE_BACKARROW_KEY_MODE);
  out->ignore_keypad_with_numlock = mode(m, GHOSTTY_MODE_IGNORE_KEYPAD_WITH_NUMLOCK);
  out->alt_esc_prefix = mode(m, GHOSTTY_MODE_ALT_ESC_PREFIX);
  out->focus_events = mode(m, GHOSTTY_MODE_FOCUS_EVENT);
  out->bracketed_paste = mode(m, GHOSTTY_MODE_BRACKETED_PASTE);
  GhosttyKittyKeyFlags k = 0;
  ghostty_terminal_get(m->t, GHOSTTY_TERMINAL_DATA_KITTY_KEYBOARD_FLAGS, &k);
  out->kitty_flags = k;
}

// libghostty's key encoder, on its own: it follows the modes it is given, so
// it works with any engine.
typedef struct {
  GhosttyKeyEncoder enc;
  GhosttyKeyEvent ev;
} MzKeys;

MzKeys* mz_keys_new(void) {
  MzKeys* k = calloc(1, sizeof(MzKeys));
  if (!k) return NULL;
  if (ghostty_key_encoder_new(NULL, &k->enc) != GHOSTTY_SUCCESS) { free(k); return NULL; }
  if (ghostty_key_event_new(NULL, &k->ev) != GHOSTTY_SUCCESS) {
    ghostty_key_encoder_free(k->enc);
    free(k);
    return NULL;
  }
  return k;
}

void mz_keys_free(MzKeys* k) {
  ghostty_key_event_free(k->ev);
  ghostty_key_encoder_free(k->enc);
  free(k);
}

// Encodes a key event into out (cap bytes); *written is how many it used,
// or how many it needs when it returns GHOSTTY_OUT_OF_SPACE. Returns the
// GhosttyResult.
int mz_keys_encode(MzKeys* k, const MzModes* md, uint16_t key, uint16_t mods, uint16_t consumed, uint8_t action,
                   const uint8_t* utf8, size_t len, uint32_t unshifted, uint8_t* out, size_t cap, size_t* written) {
  bool b;
  b = md->cursor_keys; ghostty_key_encoder_set(k->enc, GHOSTTY_KEY_ENCODER_OPT_CURSOR_KEY_APPLICATION, &b);
  b = md->keypad_keys; ghostty_key_encoder_set(k->enc, GHOSTTY_KEY_ENCODER_OPT_KEYPAD_KEY_APPLICATION, &b);
  b = md->backarrow; ghostty_key_encoder_set(k->enc, GHOSTTY_KEY_ENCODER_OPT_BACKARROW_KEY_MODE, &b);
  b = md->ignore_keypad_with_numlock;
  ghostty_key_encoder_set(k->enc, GHOSTTY_KEY_ENCODER_OPT_IGNORE_KEYPAD_WITH_NUMLOCK, &b);
  b = md->alt_esc_prefix; ghostty_key_encoder_set(k->enc, GHOSTTY_KEY_ENCODER_OPT_ALT_ESC_PREFIX, &b);
  GhosttyKittyKeyFlags kf = md->kitty_flags;
  ghostty_key_encoder_set(k->enc, GHOSTTY_KEY_ENCODER_OPT_KITTY_FLAGS, &kf);

  ghostty_key_event_set_action(k->ev, (GhosttyKeyAction)action);
  ghostty_key_event_set_key(k->ev, (GhosttyKey)key);
  ghostty_key_event_set_mods(k->ev, mods);
  ghostty_key_event_set_consumed_mods(k->ev, consumed);
  ghostty_key_event_set_utf8(k->ev, (GhosttyString){.ptr = utf8, .len = len});
  ghostty_key_event_set_unshifted_codepoint(k->ev, unshifted);
  return ghostty_key_encoder_encode(k->enc, k->ev, out, cap, written);
}

// --- Selection, with libghostty's gestures (clicks, words, lines) ---

static GhosttyGridRef viewport_ref(Mz* m, uint16_t col, uint16_t row, int* ok) {
  GhosttyGridRef ref = {0};
  GhosttyPoint p = {.tag = GHOSTTY_POINT_TAG_VIEWPORT, .value = {.coordinate = {.x = col, .y = row}}};
  *ok = ghostty_terminal_grid_ref(m->t, p, &ref) == GHOSTTY_SUCCESS;
  return ref;
}

// Where a drag wants the viewport to go: 0 nowhere, 1 up, 2 down.
static int autoscroll(Mz* m) {
  GhosttySelectionGestureAutoscroll a = GHOSTTY_SELECTION_GESTURE_AUTOSCROLL_NONE;
  ghostty_selection_gesture_get(m->gesture, m->t, GHOSTTY_SELECTION_GESTURE_DATA_AUTOSCROLL, &a);
  return a;
}

// kind: 0 press, 1 drag, 2 release. (col, row) is the cell under the
// pointer, clamped to the grid; (x, y) the pointer in surface pixels.
// Installs the resulting selection as the terminal's. Returns bit 0 if there
// is one after the event, and in bits 1-2 where a drag wants to scroll
// (see autoscroll).
int mz_select(Mz* m, int kind, uint16_t col, uint16_t row, double x, double y, uint64_t time_ns, uint32_t cols,
              uint32_t cell_w, uint32_t pad_left, uint32_t height) {
  GhosttySelectionGestureEvent ev = kind == 0 ? m->press : kind == 1 ? m->drag : m->release;
  int ok = 0;
  GhosttyGridRef ref = viewport_ref(m, col, row, &ok);
  if (ok) ghostty_selection_gesture_event_set(ev, GHOSTTY_SELECTION_GESTURE_EVENT_OPT_REF, &ref);
  else if (kind != 2) return 0;
  GhosttySurfacePosition pos = {.x = x, .y = y};
  ghostty_selection_gesture_event_set(ev, GHOSTTY_SELECTION_GESTURE_EVENT_OPT_POSITION, &pos);
  if (kind == 0) ghostty_selection_gesture_event_set(ev, GHOSTTY_SELECTION_GESTURE_EVENT_OPT_TIME_NS, &time_ns);
  if (kind == 1) {
    GhosttySelectionGestureGeometry g = {.columns = cols, .cell_width = cell_w, .padding_left = pad_left, .screen_height = height};
    ghostty_selection_gesture_event_set(ev, GHOSTTY_SELECTION_GESTURE_EVENT_OPT_GEOMETRY, &g);
  }
  GhosttySelection sel = {0};
  GhosttyResult r = ghostty_selection_gesture_event(m->gesture, m->t, ev, &sel);
  if (r == GHOSTTY_SUCCESS) {
    ghostty_terminal_set(m->t, GHOSTTY_TERMINAL_OPT_SELECTION, &sel);
    return 1 | autoscroll(m) << 1;
  }
  // A plain press clears what was selected.
  if (kind == 0) ghostty_terminal_set(m->t, GHOSTTY_TERMINAL_OPT_SELECTION, NULL);
  GhosttySelection cur = {0};
  return ghostty_terminal_get(m->t, GHOSTTY_TERMINAL_DATA_SELECTION, &cur) == GHOSTTY_SUCCESS;
}

void mz_select_clear(Mz* m) {
  ghostty_selection_gesture_reset(m->gesture, m->t);
  ghostty_terminal_set(m->t, GHOSTTY_TERMINAL_OPT_SELECTION, NULL);
}

// The selected text, as Ghostty copies it (unwrapped and trimmed), in a
// buffer to free with mz_free; NULL if nothing is selected.
uint8_t* mz_selection_text(Mz* m, size_t* len) {
  GhosttySelection sel = {0};
  if (ghostty_terminal_get(m->t, GHOSTTY_TERMINAL_DATA_SELECTION, &sel) != GHOSTTY_SUCCESS) return NULL;
  GhosttyFormatter f;
  if (ghostty_formatter_terminal_new(NULL, &f, m->t) != GHOSTTY_SUCCESS) return NULL;
  GhosttyFormatterFormat emit = GHOSTTY_FORMATTER_FORMAT_PLAIN;
  bool yes = true;
  ghostty_formatter_set(f, GHOSTTY_FORMATTER_OPT_EMIT, &emit);
  ghostty_formatter_set(f, GHOSTTY_FORMATTER_OPT_UNWRAP, &yes);
  ghostty_formatter_set(f, GHOSTTY_FORMATTER_OPT_TRIM, &yes);
  ghostty_formatter_set(f, GHOSTTY_FORMATTER_OPT_SELECTION, &sel);
  uint8_t* buf = NULL;
  *len = 0;
  GhosttyResult r = ghostty_formatter_format_alloc(f, NULL, &buf, len);
  ghostty_formatter_free(f);
  return r == GHOSTTY_SUCCESS ? buf : NULL;
}

void mz_free(uint8_t* buf, size_t len) { ghostty_free(NULL, buf, len); }

// --- Mouse modes ---

// tracking: GhosttyMouseTrackingMode; format: GhosttyMouseFormat.
void mz_mouse_modes(Mz* m, uint8_t* tracking, uint8_t* format) {
  *tracking = mode(m, GHOSTTY_MODE_MOUSE_EVENT_ANY)      ? GHOSTTY_MOUSE_TRACKING_ANY
              : mode(m, GHOSTTY_MODE_MOUSE_EVENT_BUTTON) ? GHOSTTY_MOUSE_TRACKING_BUTTON
              : mode(m, GHOSTTY_MODE_MOUSE_EVENT_NORMAL) ? GHOSTTY_MOUSE_TRACKING_NORMAL
              : mode(m, GHOSTTY_MODE_MOUSE_EVENT_X10)    ? GHOSTTY_MOUSE_TRACKING_X10
                                                         : GHOSTTY_MOUSE_TRACKING_NONE;
  *format = mode(m, GHOSTTY_MODE_MOUSE_FORMAT_SGR_PIXELS) ? GHOSTTY_MOUSE_FORMAT_SGR_PIXELS
            : mode(m, GHOSTTY_MODE_MOUSE_FORMAT_SGR)      ? GHOSTTY_MOUSE_FORMAT_SGR
            : mode(m, GHOSTTY_MODE_MOUSE_FORMAT_URXVT)    ? GHOSTTY_MOUSE_FORMAT_URXVT
            : mode(m, GHOSTTY_MODE_MOUSE_FORMAT_UTF8)     ? GHOSTTY_MOUSE_FORMAT_UTF8
                                                          : GHOSTTY_MOUSE_FORMAT_X10;
}

// --- libghostty's mouse encoder, on its own like the key encoder ---

typedef struct {
  GhosttyMouseEncoder enc;
  GhosttyMouseEvent ev;
} MzMouse;

MzMouse* mz_mouse_new(void) {
  MzMouse* k = calloc(1, sizeof(MzMouse));
  if (!k) return NULL;
  if (ghostty_mouse_encoder_new(NULL, &k->enc) != GHOSTTY_SUCCESS) { free(k); return NULL; }
  if (ghostty_mouse_event_new(NULL, &k->ev) != GHOSTTY_SUCCESS) {
    ghostty_mouse_encoder_free(k->enc);
    free(k);
    return NULL;
  }
  bool yes = true;
  ghostty_mouse_encoder_set(k->enc, GHOSTTY_MOUSE_ENCODER_OPT_TRACK_LAST_CELL, &yes);
  return k;
}

void mz_mouse_free(MzMouse* k) {
  ghostty_mouse_event_free(k->ev);
  ghostty_mouse_encoder_free(k->enc);
  free(k);
}

// action: GhosttyMouseAction; button: GhosttyMouseButton, 0 for none.
int mz_mouse_encode(MzMouse* k, uint8_t tracking, uint8_t format, uint32_t w, uint32_t h, uint32_t cell_w,
                    uint32_t cell_h, uint32_t pad, uint8_t any_pressed, uint8_t action, uint8_t button, uint16_t mods,
                    float x, float y, uint8_t* out, size_t cap, size_t* written) {
  GhosttyMouseTrackingMode t = tracking;
  GhosttyMouseFormat f = format;
  ghostty_mouse_encoder_set(k->enc, GHOSTTY_MOUSE_ENCODER_OPT_EVENT, &t);
  ghostty_mouse_encoder_set(k->enc, GHOSTTY_MOUSE_ENCODER_OPT_FORMAT, &f);
  GhosttyMouseEncoderSize size = GHOSTTY_INIT_SIZED(GhosttyMouseEncoderSize);
  size.screen_width = w;
  size.screen_height = h;
  size.cell_width = cell_w;
  size.cell_height = cell_h;
  size.padding_top = size.padding_bottom = size.padding_left = size.padding_right = pad;
  ghostty_mouse_encoder_set(k->enc, GHOSTTY_MOUSE_ENCODER_OPT_SIZE, &size);
  bool any = any_pressed;
  ghostty_mouse_encoder_set(k->enc, GHOSTTY_MOUSE_ENCODER_OPT_ANY_BUTTON_PRESSED, &any);
  ghostty_mouse_event_set_action(k->ev, (GhosttyMouseAction)action);
  if (button) ghostty_mouse_event_set_button(k->ev, (GhosttyMouseButton)button);
  else ghostty_mouse_event_clear_button(k->ev);
  ghostty_mouse_event_set_mods(k->ev, mods);
  ghostty_mouse_event_set_position(k->ev, (GhosttyMousePosition){.x = x, .y = y});
  return ghostty_mouse_encoder_encode(k->enc, k->ev, out, cap, written);
}

// --- Pastes ---

// Encodes data (changed in place) for the PTY; see ghostty_paste_encode.
int mz_paste_encode(uint8_t* data, size_t len, uint8_t bracketed, uint8_t* out, size_t cap, size_t* written) {
  return ghostty_paste_encode((char*)data, len, bracketed, out, cap, written);
}

// --- Palette ---

// The first 16 colours of the palette (0xRRGGBB); the rest stay the
// built-in ones.
void mz_set_ansi(Mz* m, const uint32_t* ansi) {
  GhosttyColorRgb pal[256];
  if (ghostty_terminal_get(m->t, GHOSTTY_TERMINAL_DATA_COLOR_PALETTE_DEFAULT, pal) != GHOSTTY_SUCCESS) return;
  for (int i = 0; i < 16; i++) pal[i] = (GhosttyColorRgb){ansi[i] >> 16, (ansi[i] >> 8) & 0xff, ansi[i] & 0xff};
  ghostty_terminal_set(m->t, GHOSTTY_TERMINAL_OPT_COLOR_PALETTE, pal);
}

// A step of a drag past the edge: scrolls one row and extends the
// selection. Returns like mz_select; 0 when the drag is over.
int mz_select_tick(Mz* m, uint16_t col, uint16_t row, double x, double y, uint32_t cols, uint32_t cell_w,
                   uint32_t pad_left, uint32_t height) {
  GhosttyPointCoordinate at = {.x = col, .y = row};
  ghostty_selection_gesture_event_set(m->tick, GHOSTTY_SELECTION_GESTURE_EVENT_OPT_VIEWPORT, &at);
  GhosttySurfacePosition pos = {.x = x, .y = y};
  ghostty_selection_gesture_event_set(m->tick, GHOSTTY_SELECTION_GESTURE_EVENT_OPT_POSITION, &pos);
  GhosttySelectionGestureGeometry g = {.columns = cols, .cell_width = cell_w, .padding_left = pad_left, .screen_height = height};
  ghostty_selection_gesture_event_set(m->tick, GHOSTTY_SELECTION_GESTURE_EVENT_OPT_GEOMETRY, &g);
  GhosttySelection sel = {0};
  if (ghostty_selection_gesture_event(m->gesture, m->t, m->tick, &sel) != GHOSTTY_SUCCESS) return 0;
  ghostty_terminal_set(m->t, GHOSTTY_TERMINAL_OPT_SELECTION, &sel);
  return 1 | autoscroll(m) << 1;
}

// --- Search ---

// Searches for needle (len bytes; 0 ends the search). The selected match
// becomes the terminal's selection.
void mz_search_set(Mz* m, const uint8_t* needle, size_t len) {
  if (len == 0) {
    if (m->search) {
      ghostty_search_free(m->search);
      m->search = NULL;
    }
    return;
  }
  if (!m->search && ghostty_search_new(NULL, &m->search, m->t) != GHOSTTY_SUCCESS) {
    m->search = NULL;
    return;
  }
  GhosttyString s = {.ptr = needle, .len = len};
  ghostty_search_set(m->search, GHOSTTY_SEARCH_OPT_NEEDLE, &s);
}

static void install_selected(Mz* m) {
  GhosttySelection sel = {0};
  if (ghostty_search_get(m->search, GHOSTTY_SEARCH_DATA_SELECTED_MATCH, &sel) == GHOSTTY_SUCCESS)
    ghostty_terminal_set(m->t, GHOSTTY_TERMINAL_OPT_SELECTION, &sel);
}

// Catches the search up with the terminal. total: matches; index: the
// selected one from the newest (0), or -1.
void mz_search_update(Mz* m, size_t* total, intptr_t* index) {
  *total = 0;
  *index = -1;
  if (!m->search) return;
  ghostty_search_run(m->search);
  ghostty_search_get(m->search, GHOSTTY_SEARCH_DATA_TOTAL_MATCHES, total);
  size_t i = 0;
  if (ghostty_search_get(m->search, GHOSTTY_SEARCH_DATA_SELECTED_INDEX, &i) == GHOSTTY_SUCCESS) *index = (intptr_t)i;
}

// Selects the next match (older, up) or the previous one (newer, down),
// scrolling to it.
void mz_search_step(Mz* m, int older) {
  if (!m->search) return;
  ghostty_search_run(m->search);
  if ((older ? ghostty_search_select_next(m->search) : ghostty_search_select_prev(m->search)) == GHOSTTY_SUCCESS)
    install_selected(m);
}

// The matches on screen as cell spans (x0, y0, x1, y1, inclusive) into
// out (4 per match, cap matches). Returns how many.
size_t mz_search_spans(Mz* m, uint16_t* out, size_t cap, uint16_t rows) {
  if (!m->search) return 0;
  GhosttySelection buf[256];
  GhosttySelectionBuffer sb = {.ptr = buf, .cap = 256};
  if (ghostty_search_get(m->search, GHOSTTY_SEARCH_DATA_VIEWPORT_MATCHES, &sb) != GHOSTTY_SUCCESS) return 0;
  size_t n = 0;
  for (size_t i = 0; i < sb.len && n < cap; i++) {
    GhosttyPointCoordinate a, b;
    if (ghostty_terminal_point_from_grid_ref(m->t, &buf[i].start, GHOSTTY_POINT_TAG_VIEWPORT, &a) != GHOSTTY_SUCCESS) continue;
    if (ghostty_terminal_point_from_grid_ref(m->t, &buf[i].end, GHOSTTY_POINT_TAG_VIEWPORT, &b) != GHOSTTY_SUCCESS) continue;
    if (a.y >= rows || b.y >= rows) continue;
    out[n * 4] = a.x;
    out[n * 4 + 1] = a.y;
    out[n * 4 + 2] = b.x;
    out[n * 4 + 3] = b.y;
    n++;
  }
  return n;
}

// --- Images (Kitty graphics) ---

typedef struct {
  uint32_t id;
  int32_t layer;  // GhosttyImageLayer
  uint64_t generation;
  int32_t z, col, row;
  uint32_t off_x, off_y, width, height;
  uint32_t src_x, src_y, src_w, src_h;
} MzImage;

// The images to draw, as of the last snapshot. Returns how many (up to cap).
size_t mz_images(Mz* m, MzImage* out, size_t cap) {
  if (ghostty_render_state_get(m->rs, GHOSTTY_RENDER_STATE_DATA_IMAGE_ITERATOR, &m->images) != GHOSTTY_SUCCESS) return 0;
  size_t n = 0;
  while (n < cap && ghostty_render_state_image_iterator_next(m->images)) {
    GhosttyImageProtocol protocol = GHOSTTY_IMAGE_PROTOCOL_KITTY;
    ghostty_render_state_image_get(m->images, GHOSTTY_RENDER_STATE_IMAGE_DATA_PROTOCOL, &protocol);
    if (protocol != GHOSTTY_IMAGE_PROTOCOL_KITTY) continue;
    MzImage* im = &out[n];
    GhosttyImageLayer layer = GHOSTTY_IMAGE_LAYER_ABOVE_TEXT;
    GhosttyRenderStateImageData keys[] = {
        GHOSTTY_RENDER_STATE_IMAGE_DATA_IMAGE_ID,     GHOSTTY_RENDER_STATE_IMAGE_DATA_IMAGE_GENERATION,
        GHOSTTY_RENDER_STATE_IMAGE_DATA_LAYER,        GHOSTTY_RENDER_STATE_IMAGE_DATA_Z,
        GHOSTTY_RENDER_STATE_IMAGE_DATA_VIEWPORT_COL, GHOSTTY_RENDER_STATE_IMAGE_DATA_VIEWPORT_ROW,
        GHOSTTY_RENDER_STATE_IMAGE_DATA_CELL_OFFSET_X, GHOSTTY_RENDER_STATE_IMAGE_DATA_CELL_OFFSET_Y,
        GHOSTTY_RENDER_STATE_IMAGE_DATA_PIXEL_WIDTH,  GHOSTTY_RENDER_STATE_IMAGE_DATA_PIXEL_HEIGHT,
        GHOSTTY_RENDER_STATE_IMAGE_DATA_SOURCE_X,     GHOSTTY_RENDER_STATE_IMAGE_DATA_SOURCE_Y,
        GHOSTTY_RENDER_STATE_IMAGE_DATA_SOURCE_WIDTH, GHOSTTY_RENDER_STATE_IMAGE_DATA_SOURCE_HEIGHT,
    };
    void* values[] = {&im->id,    &im->generation, &layer,      &im->z,      &im->col,   &im->row,   &im->off_x,
                      &im->off_y, &im->width,      &im->height, &im->src_x, &im->src_y, &im->src_w, &im->src_h};
    if (ghostty_render_state_image_get_multi(m->images, 14, keys, values, NULL) != GHOSTTY_SUCCESS) continue;
    im->layer = layer;
    n++;
  }
  return n;
}

// The pixels of image id: borrowed until the terminal changes. format:
// GhosttyKittyImageFormat. Returns 0 on success.
int mz_image_pixels(Mz* m, uint32_t id, uint32_t* w, uint32_t* h, uint8_t* format, const uint8_t** px, size_t* len) {
  GhosttyKittyGraphics g = NULL;
  if (ghostty_terminal_get(m->t, GHOSTTY_TERMINAL_DATA_KITTY_GRAPHICS, &g) != GHOSTTY_SUCCESS || !g) return 1;
  GhosttyKittyGraphicsImage im = ghostty_kitty_graphics_image(g, id);
  if (!im) return 1;
  GhosttyKittyImageFormat f = GHOSTTY_KITTY_IMAGE_FORMAT_RGBA;
  GhosttyString data = {0};
  if (ghostty_kitty_graphics_image_get(im, GHOSTTY_KITTY_GRAPHICS_IMAGE_DATA_WIDTH, w) != GHOSTTY_SUCCESS) return 1;
  ghostty_kitty_graphics_image_get(im, GHOSTTY_KITTY_GRAPHICS_IMAGE_DATA_HEIGHT, h);
  ghostty_kitty_graphics_image_get(im, GHOSTTY_KITTY_GRAPHICS_IMAGE_DATA_FORMAT, &f);
  if (ghostty_kitty_graphics_image_get(im, GHOSTTY_KITTY_GRAPHICS_IMAGE_DATA_PIXELS, &data) != GHOSTTY_SUCCESS) return 1;
  *format = f;
  *px = data.ptr;
  *len = data.len;
  return 0;
}

// Installs the PNG decoder, for the whole process.
void mz_set_png_decoder(GhosttySysDecodePngFn decode) { ghostty_sys_set(GHOSTTY_SYS_OPT_DECODE_PNG, (const void*)decode); }
