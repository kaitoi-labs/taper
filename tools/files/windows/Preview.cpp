// The shell supplies a stream, never a pathname. Both interfaces run in
// the shell's isolated hosts and call the same renderer as Quick Look.
#define NOMINMAX
#include <algorithm>
#define UNICODE
#define _UNICODE
#include "../preview.h"
#include <windows.h>
#include <GL/gl.h>
#include <cmath>
#include <commctrl.h>
#include <cstring>
#include <cwctype>
#include <new>
#include <richedit.h>
#include <shlwapi.h>
#include <shobjidl.h>
#include <thumbcache.h>
#include <windowsx.h>

static const CLSID handler = {0x5ec2215e, 0xe443, 0x465a, {0x9c, 0x88, 0xa7, 0x90, 0x92, 0x58, 0xd8, 0x3c}};
static LONG objects;
static const ULONG limit = static_cast<ULONG>(script_preview_limit());
static void decode(const char *text, wchar_t *dst, int n) {
  MultiByteToWideChar(CP_UTF8, 0, text, -1, dst, n);
}

struct Request {
  LONG refs = 1, stop = 0;
  ULONG length = 0;
  BYTE *bytes = new (std::nothrow) BYTE[limit + 1];
  UINT width = 0, height = 0;
  wchar_t name[64]{}, info[128]{};
  HBITMAP bitmap = nullptr;
  DisplayVertex *points = nullptr;
  uint32_t *indices = nullptr;
  GLsizei count = 0;
  float *uv = nullptr;
  BYTE *tiles = nullptr;
  GLsizei side = 0, layers = 0;
  HMODULE self = nullptr;
  Request() { InterlockedIncrement(&objects); }
  ~Request() {
    delete[] bytes;
    delete[] uv;
    delete[] tiles;
    delete[] indices;
    delete[] points;
    if (bitmap)
      DeleteObject(bitmap);
    InterlockedDecrement(&objects);
  }
  void release() {
    if (!InterlockedDecrement(&refs))
      delete this;
  }
  static bool cancelled(void *ctx) {
    return InterlockedCompareExchange(&static_cast<Request *>(ctx)->stop, 0, 0) != 0;
  }
  static void receive(void *ctx, const uint8_t *rgb, const char *title, const char *details) {
    auto &r = *static_cast<Request *>(ctx);
    BITMAPINFO b{};
    auto &h = b.bmiHeader;
    h.biSize = sizeof(h);
    h.biWidth = r.width;
    h.biHeight = -LONG(r.height);
    h.biPlanes = 1;
    h.biBitCount = 32;
    h.biCompression = BI_RGB;
    void *pixels = nullptr;
    r.bitmap = CreateDIBSection(nullptr, &b, DIB_RGB_COLORS, &pixels, nullptr, 0);
    if (!r.bitmap)
      return;
    for (UINT i = 0; i < r.width * r.height; i++, rgb += 3)
      static_cast<DWORD *>(pixels)[i] = 0xff000000u | DWORD(rgb[0]) << 16 | DWORD(rgb[1]) << 8 | rgb[2];
    decode(title, r.name, 64);
    decode(details, r.info, 128);
  }
  static void receiveModel(void *ctx, const DisplayVertex *vertices, size_t length,
                           const uint32_t *indices, size_t indexCount) {
    auto &r = *static_cast<Request *>(ctx);
    if (indexCount) {
      r.indices = new (std::nothrow) uint32_t[indexCount];
      if (!r.indices)
        return;
      std::memcpy(r.indices, indices, indexCount * sizeof(uint32_t));
    }
    r.points = new (std::nothrow) DisplayVertex[length];
    if (r.points) {
      std::memcpy(r.points, vertices, length * sizeof(DisplayVertex));
      r.count = GLsizei(indexCount ? indexCount : length);
    }
  }
  static void receiveMaps(void *ctx, const float *coords, size_t vertices,
                          const BYTE *pixels, size_t size, size_t count) {
    auto &r = *static_cast<Request *>(ctx);
    const auto bytes = size * size * 4 * count;
    r.uv = new (std::nothrow) float[vertices * 2];
    r.tiles = new (std::nothrow) BYTE[bytes];
    if (!r.uv || !r.tiles)
      return;
    std::memcpy(r.uv, coords, vertices * 2 * sizeof(float));
    std::memcpy(r.tiles, pixels, bytes);
    r.layers = GLsizei(count);
    r.side = GLsizei(size);
  }
  void render(bool interactive = false) {
    script_preview_report(bytes, length, width, height, this, cancelled, receive,
                          interactive ? receiveModel : nullptr, receiveMaps,
                          [](void *p, const char *message) {
                            auto &r = *static_cast<Request *>(p);
                            decode(message, r.info, 128);
                          });
  }
  static DWORD WINAPI start(void *ctx) {
    auto *job = static_cast<Request *>(ctx);
    auto module = job->self;
    job->render(true);
    job->release();
    FreeLibraryAndExitThread(module, 0);
    return 0;
  }
};

// Show the input as text even if it happens to start with an RTF control word.
static void source(HWND edit, Request &r) {
  auto *text = new (std::nothrow) wchar_t[r.length + 2]();
  if (!text)
    return;
  text[0] = L' ';
  int end = 1 + MultiByteToWideChar(CP_UTF8, 0, reinterpret_cast<const char *>(r.bytes),
                                    std::min(r.length, limit), text + 1, r.length);
  int n = 0;
  for (int i = 0; i < end; i++) {
    if (text[i] == L'\r' && text[i + 1] == L'\n')
      continue;
    text[n++] = text[i] == L'\n' ? L'\r' : text[i] ? text[i] : L'\ufffd';
  }
  text[n] = 0;
  SendMessageW(edit, WM_SETREDRAW, FALSE, 0);
  SendMessageW(edit, EM_EXLIMITTEXT, 0, limit + 4);
  SetWindowTextW(edit, text);
  CHARFORMAT2W f{};
  f.cbSize = sizeof f;
  f.dwMask = CFM_FACE | CFM_SIZE;
  f.yHeight = 200;
  lstrcpyW(f.szFaceName, L"Consolas");
  SendMessageW(edit, EM_SETCHARFORMAT, SCF_ALL, LPARAM(&f));
  f.dwMask = CFM_COLOR;
  int spans = 0;
  for (int i = 0; i < n && i < 65536 && spans < 3500;) {
    int a = i++;
    wchar_t c = text[a];
    if (c == '/' && text[i] == '/') {
      while (i < n && text[i] != L'\r')
        i++;
      f.crTextColor = RGB(85, 103, 99);
    } else if (iswdigit(c) || c == '#') {
      while (i < n && (iswalnum(text[i]) || text[i] == '.'))
        i++;
      f.crTextColor = RGB(164, 55, 9);
    } else if (iswalpha(c) || c == '_') {
      while (i < n && (iswalnum(text[i]) || text[i] == '_'))
        i++;
      f.crTextColor = text[i] == '(' ? RGB(18, 91, 151) : RGB(100, 52, 150);
    } else
      continue;
    SendMessageW(edit, EM_SETSEL, a, i);
    SendMessageW(edit, EM_SETCHARFORMAT, SCF_SELECTION, LPARAM(&f));
    spans++;
  }
  SendMessageW(edit, EM_SETSEL, 0, 0);
  SendMessageW(edit, EM_SCROLLCARET, 0, 0);
  SendMessageW(edit, WM_SETREDRAW, TRUE, 0);
  delete[] text;
}

// Use the stock Windows GL interface only if the host can provide a context.
// Otherwise leave the same native still visible behind the control.
struct Orbit {
  HWND hwnd = nullptr;
  HDC dc = nullptr;
  HGLRC context = nullptr;
  Request *mesh = nullptr;
  // Owned by the WGL context. The engine caps the number of shared tiles at 16.
  GLuint textures[16]{};
  POINT start{};
  float yaw = 0, pitch = 0, zoom = 1;
  static LRESULT CALLBACK window(HWND h, UINT msg, WPARAM w, LPARAM l, UINT_PTR id, DWORD_PTR data) {
    auto &v = *reinterpret_cast<Orbit *>(data);
    POINT p{GET_X_LPARAM(l), GET_Y_LPARAM(l)};
    switch (msg) {
    case WM_PAINT: {
      PAINTSTRUCT ps{};
      BeginPaint(h, &ps);
      v.draw();
      EndPaint(h, &ps);
      return 0;
    }
    case WM_ERASEBKGND:
      return 1;
    case WM_SIZE:
      InvalidateRect(h, nullptr, FALSE);
      return 0;
    case WM_LBUTTONDOWN:
      SetCapture(h);
      SetFocus(h);
      v.start = p;
      return 0;
    case WM_LBUTTONUP:
      if (GetCapture() == h)
        ReleaseCapture();
      return 0;
    case WM_LBUTTONDBLCLK:
      v.pitch = v.yaw = 0;
      v.zoom = 1;
      break;
    case WM_MOUSEMOVE:
      if (GetCapture() != h)
        return 0;
      v.yaw += 0.5f * (p.x - v.start.x);
      v.pitch += 0.5f * (p.y - v.start.y);
      v.start = p;
      break;
    case WM_MOUSEWHEEL:
      v.zoom = std::clamp(v.zoom * std::exp(GET_WHEEL_DELTA_WPARAM(w) * 0.001f), 0.15f, 8.f);
      break;
    case WM_NCDESTROY:
      RemoveWindowSubclass(h, window, id);
      if (v.context)
        wglDeleteContext(v.context);
      if (v.dc)
        ReleaseDC(h, v.dc);
      v = Orbit();
      return DefSubclassProc(h, msg, w, l);
    default:
      return DefSubclassProc(h, msg, w, l);
    }
    InvalidateRect(h, nullptr, FALSE);
    return 0;
  }
  void create(HWND parent, Request *job) {
    if (!job->points)
      return;
    hwnd = CreateWindowExW(0, L"STATIC", L"", WS_CHILD | SS_NOTIFY, 0, 0, 1, 1, parent, nullptr, nullptr,
                           nullptr);
    if (!hwnd)
      return;
    if (!SetWindowSubclass(hwnd, window, 1, DWORD_PTR(this))) {
      DestroyWindow(hwnd);
      hwnd = nullptr;
      return;
    }
    dc = GetDC(hwnd);
    PIXELFORMATDESCRIPTOR p{};
    p.nSize = sizeof(p);
    p.nVersion = 1;
    p.dwFlags = PFD_DRAW_TO_WINDOW | PFD_SUPPORT_OPENGL | PFD_DOUBLEBUFFER;
    p.iPixelType = PFD_TYPE_RGBA;
    p.cColorBits = 24;
    p.cDepthBits = 24;
    int format = dc ? ChoosePixelFormat(dc, &p) : 0;
    if (format && SetPixelFormat(dc, format, &p))
      context = wglCreateContext(dc);
    if (!context) {
      DestroyWindow(hwnd);
      return;
    }
    mesh = job;
  }
  void draw() {
    RECT r{};
    GetClientRect(hwnd, &r);
    if (!r.bottom || !r.right || !mesh)
      return;
    auto oldContext = wglGetCurrentContext();
    auto oldDC = wglGetCurrentDC();
    if (!wglMakeCurrent(dc, context)) {
      ShowWindow(hwnd, SW_HIDE);
      return;
    }
    glViewport(0, 0, r.right, r.bottom);
    glClearColor(234 / 255.f, 237 / 255.f, 238 / 255.f, 1);
    glClear(GL_COLOR_BUFFER_BIT | GL_DEPTH_BUFFER_BIT);
    glEnable(GL_DEPTH_TEST);
    glEnable(GL_BLEND);
    glBlendFunc(GL_SRC_ALPHA, GL_ONE_MINUS_SRC_ALPHA);
    glMatrixMode(GL_PROJECTION);
    glLoadIdentity();
    double aspect = double(r.right) / r.bottom, size = std::max(1., 1.5 / aspect) / zoom;
    glOrtho(-aspect * size, aspect * size, -size, size, -32, 32);
    glMatrixMode(GL_MODELVIEW);
    glLoadIdentity();
    GLfloat direction[] = {-0.44f, 0.68f, 0.58f, 0}, light[] = {0.51f, 0.51f, 0.51f, 1},
            fill[] = {0.54f, 0.54f, 0.54f, 1};
    glEnable(GL_LIGHTING);
    glEnable(GL_LIGHT0);
    glEnable(GL_COLOR_MATERIAL);
    glLightModelfv(GL_LIGHT_MODEL_AMBIENT, fill);
    glLightfv(GL_LIGHT0, GL_POSITION, direction);
    glLightfv(GL_LIGHT0, GL_DIFFUSE, light);
    glRotatef(pitch, 1, 0, 0);
    glRotatef(yaw, 0, 0.711f, 0.703f);
    const auto *v = mesh->points;
    glEnableClientState(GL_VERTEX_ARRAY);
    glEnableClientState(GL_COLOR_ARRAY);
    glEnableClientState(GL_NORMAL_ARRAY);
    glVertexPointer(3, GL_FLOAT, sizeof(*v), v->position);
    glNormalPointer(GL_FLOAT, sizeof(*v), v->normal);
    glColorPointer(4, GL_UNSIGNED_BYTE, sizeof(*v), v->rgba);
    const bool mapped = mesh->layers > 0 && mesh->layers <= 16;
    if (mapped) {
      glEnableClientState(GL_TEXTURE_COORD_ARRAY);
      glTexCoordPointer(2, GL_FLOAT, 0, mesh->uv);
      if (!textures[0]) {
        glGenTextures(mesh->layers, textures);
        for (int i = 0; i < mesh->layers; ++i) {
          glBindTexture(GL_TEXTURE_2D, textures[i]);
          glTexParameteri(GL_TEXTURE_2D, GL_TEXTURE_MIN_FILTER, GL_LINEAR);
          glTexParameteri(GL_TEXTURE_2D, GL_TEXTURE_MAG_FILTER, GL_LINEAR);
          // Drop roughness in the fixed-function viewer. Keep transparency from the vertex.
          glTexImage2D(GL_TEXTURE_2D, 0, GL_RGB, mesh->side, mesh->side, 0, GL_RGBA, GL_UNSIGNED_BYTE,
                       mesh->tiles + i * mesh->side * mesh->side * 4);
        }
      }
    }
    auto layer = [&](int i) { return v[mesh->indices ? mesh->indices[i] : i].reserved[0]; };
    for (int first = 0; first < mesh->count;) {
      int end = mesh->count;
      if (mapped) {
        const auto id = layer(first);
        end = first + 3;
        while (end < mesh->count && layer(end) == id)
          end += 3;
        if (id && id <= mesh->layers) {
          glEnable(GL_TEXTURE_2D);
          glBindTexture(GL_TEXTURE_2D, textures[id - 1]);
        } else {
          glDisable(GL_TEXTURE_2D);
        }
      }
      if (mesh->indices)
        glDrawElements(GL_TRIANGLES, end - first, GL_UNSIGNED_INT, mesh->indices + first);
      else
        glDrawArrays(GL_TRIANGLES, first, end - first);
      first = end;
    }
    SwapBuffers(dc);
    wglMakeCurrent(oldDC, oldContext);
  }
};

class Viewer final : public IInitializeWithStream,
                     public IThumbnailProvider,
                     public IPreviewHandler,
                     public IOleWindow,
                     public IObjectWithSite {
  LONG refs = 1;
  RECT rect{};
  HWND parent = nullptr, pane = nullptr, toggle = nullptr, edit = nullptr;
  HANDLE thread = nullptr;
  HMODULE rich = nullptr;
  IUnknown *site = nullptr;
  Request *job = nullptr;
  bool ready = false;
  Orbit model;
  int unit(int n) { return MulDiv(n, GetDpiForWindow(pane), 96); }
  void layout() {
    RECT r{};
    GetClientRect(pane, &r);
    if (toggle)
      MoveWindow(toggle, r.right - unit(85), unit(6), unit(79), unit(25), TRUE);
    if (model.hwnd)
      MoveWindow(model.hwnd, 0, unit(60), r.right, std::max(0L, r.bottom - unit(60)), TRUE);
    if (edit)
      MoveWindow(edit, 0, unit(60), r.right, std::max(0L, r.bottom - unit(60)), TRUE);
  }
  void switchView(bool show) {
    if (show && !edit) {
      rich = LoadLibraryExW(L"Msftedit.dll", nullptr, LOAD_LIBRARY_SEARCH_SYSTEM32);
      if (rich) {
        edit = CreateWindowExW(0, MSFTEDIT_CLASS, L"",
                               WS_CHILD | WS_VSCROLL | ES_MULTILINE | ES_READONLY | ES_AUTOVSCROLL, 0, 0, 0,
                               0, pane, nullptr, nullptr, nullptr);
        if (edit) {
          source(edit, *job);
          layout();
        }
      }
    }
    if (model.hwnd)
      ShowWindow(model.hwnd, show ? SW_HIDE : SW_SHOW);
    if (edit)
      ShowWindow(edit, show ? SW_SHOW : SW_HIDE);
    SetWindowTextW(toggle, show ? L"Model" : L"Source");
    InvalidateRect(pane, nullptr, TRUE);
  }
  void paint() {
    PAINTSTRUCT ps{};
    HDC dc = BeginPaint(pane, &ps);
    RECT r{};
    GetClientRect(pane, &r);
    FillRect(dc, &r, GetSysColorBrush(COLOR_WINDOW));
    SelectObject(dc, GetStockObject(DEFAULT_GUI_FONT));
    SetBkMode(dc, TRANSPARENT);
    SetTextColor(dc, GetSysColor(COLOR_WINDOWTEXT));
    RECT line{unit(10), unit(7), r.right - unit(92), unit(30)};
    auto label = ready ? (job->bitmap ? job->name : L"Model unavailable") : L"Rendering…";
    auto fmt = DT_LEFT | DT_SINGLELINE | DT_VCENTER | DT_END_ELLIPSIS | DT_NOPREFIX;
    DrawTextW(dc, label, -1, &line, fmt);
    line = {unit(10), unit(32), r.right - unit(8), unit(55)};
    if (ready)
      DrawTextW(dc, job->info[0] ? job->info : L"Source preview", -1, &line, fmt);
    int top = unit(60), height = r.bottom - top;
    if (ready && job->bitmap && height > 0 && r.right > 0) {
      int w = std::min(int(r.right), height * int(job->width) / int(job->height)),
          h = w * int(job->height) / int(job->width);
      HDC src = CreateCompatibleDC(dc);
      auto old = SelectObject(src, job->bitmap);
      SetStretchBltMode(dc, HALFTONE);
      SetBrushOrgEx(dc, 0, 0, nullptr);
      StretchBlt(dc, (r.right - w) / 2, top + (height - h) / 2, w, h, src, 0, 0, job->width, job->height,
                 SRCCOPY);
      SelectObject(src, old);
      DeleteDC(src);
    }
    EndPaint(pane, &ps);
  }
  static LRESULT CALLBACK window(HWND hwnd, UINT msg, WPARAM w, LPARAM l, UINT_PTR id, DWORD_PTR data) {
    auto &v = *reinterpret_cast<Viewer *>(data);
    switch (msg) {
    case WM_TIMER:
      if (w == 1 && v.thread && WaitForSingleObject(v.thread, 0) == WAIT_OBJECT_0) {
        KillTimer(hwnd, 1);
        CloseHandle(v.thread);
        v.thread = nullptr;
        v.model.create(hwnd, v.job);
        v.layout();
        v.ready = true;
        EnableWindow(v.toggle, v.job->bitmap != nullptr);
        v.switchView(!v.job->bitmap);
      }
      return 0;
    case WM_COMMAND:
      if (HWND(l) == v.toggle && v.ready && HIWORD(w) == BN_CLICKED)
        v.switchView(!v.edit || !IsWindowVisible(v.edit));
      return 0;
    case WM_SIZE:
      v.layout();
      return 0;
    case WM_PAINT:
      v.paint();
      return 0;
    case WM_NCDESTROY:
      RemoveWindowSubclass(hwnd, window, id);
      v.pane = v.edit = v.toggle = nullptr;
      break;
    }
    return DefSubclassProc(hwnd, msg, w, l);
  }

public:
  Viewer() { InterlockedIncrement(&objects); }
  ~Viewer() {
    Unload();
    if (site)
      site->Release();
    InterlockedDecrement(&objects);
  }
  HRESULT STDMETHODCALLTYPE QueryInterface(REFIID iid, void **out) override {
    static const QITAB table[] = {
        QITABENT(Viewer, IInitializeWithStream), QITABENT(Viewer, IThumbnailProvider),
        QITABENT(Viewer, IPreviewHandler),       QITABENT(Viewer, IOleWindow),
        QITABENT(Viewer, IObjectWithSite),       {nullptr, 0}};
    return QISearch(static_cast<IInitializeWithStream *>(this), table, iid, out);
  }
  ULONG STDMETHODCALLTYPE AddRef() override { return InterlockedIncrement(&refs); }
  ULONG STDMETHODCALLTYPE Release() override {
    LONG n = InterlockedDecrement(&refs);
    if (!n)
      delete this;
    return n;
  }
  HRESULT STDMETHODCALLTYPE Initialize(IStream *input, DWORD) override {
    if (!input)
      return E_POINTER;
    if (job)
      return HRESULT_FROM_WIN32(ERROR_ALREADY_INITIALIZED);
    Request *r = new (std::nothrow) Request();
    if (!r)
      return E_OUTOFMEMORY;
    if (!r->bytes) {
      r->release();
      return E_OUTOFMEMORY;
    }
    while (r->length < limit + 1) {
      ULONG count = 0;
      HRESULT hr = input->Read(r->bytes + r->length, limit + 1 - r->length, &count);
      if (FAILED(hr)) {
        r->release();
        return hr;
      }
      r->length += count;
      if (!count || hr == S_FALSE)
        break;
    }
    job = r;
    return S_OK;
  }
  HRESULT STDMETHODCALLTYPE GetThumbnail(UINT side, HBITMAP *image, WTS_ALPHATYPE *alpha) override {
    if (!image || !alpha)
      return E_POINTER;
    *image = nullptr;
    *alpha = WTSAT_RGB;
    if (!job || pane || thread || ready || !side)
      return E_INVALIDARG;
    job->width = job->height = std::min(side, 512u);
    job->render();
    if (!job->bitmap)
      return E_FAIL;
    *image = job->bitmap;
    job->bitmap = nullptr;
    return S_OK;
  }
  HRESULT STDMETHODCALLTYPE SetWindow(HWND hwnd, const RECT *bounds) override {
    if (!hwnd)
      return E_INVALIDARG;
    parent = hwnd;
    if (pane)
      SetParent(pane, parent);
    return SetRect(bounds);
  }
  HRESULT STDMETHODCALLTYPE SetRect(const RECT *bounds) override {
    if (!bounds)
      return E_POINTER;
    rect = *bounds;
    if (pane)
      MoveWindow(pane, rect.left, rect.top, rect.right - rect.left, rect.bottom - rect.top, TRUE);
    return S_OK;
  }
  HRESULT STDMETHODCALLTYPE DoPreview() override {
    if (!job || !parent || pane || thread || ready)
      return E_UNEXPECTED;
    pane = CreateWindowExW(0, L"STATIC", L"", WS_CHILD | WS_CLIPCHILDREN, 0, 0, 1, 1, parent, nullptr,
                           nullptr, nullptr);
    if (!pane || !SetWindowSubclass(pane, window, 1, DWORD_PTR(this)))
      return E_FAIL;
    toggle = CreateWindowExW(0, L"BUTTON", L"Source", WS_CHILD | WS_VISIBLE | WS_TABSTOP, 0, 0, 1, 1, pane,
                             nullptr, nullptr, nullptr);
    EnableWindow(toggle, FALSE);
    SetRect(&rect);
    ShowWindow(pane, SW_SHOW);
    job->width = 1050;
    job->height = 700;
    if (!GetModuleHandleExW(GET_MODULE_HANDLE_EX_FLAG_FROM_ADDRESS, reinterpret_cast<LPCWSTR>(&objects),
                            &job->self))
      return E_FAIL;
    InterlockedIncrement(&job->refs);
    thread = CreateThread(nullptr, 4 * 1024 * 1024, Request::start, job, STACK_SIZE_PARAM_IS_A_RESERVATION,
                          nullptr);
    if (!thread) {
      FreeLibrary(job->self);
      job->release();
      return E_FAIL;
    }
    return SetTimer(pane, 1, 35, nullptr) ? S_OK : E_FAIL;
  }
  HRESULT STDMETHODCALLTYPE Unload() override {
    if (job)
      InterlockedExchange(&job->stop, 1);
    if (pane)
      DestroyWindow(pane);
    if (thread) {
      CloseHandle(thread);
      thread = nullptr;
    }
    if (job) {
      job->release();
      job = nullptr;
    }
    if (rich) {
      FreeLibrary(rich);
      rich = nullptr;
    }
    ready = false;
    parent = pane = toggle = edit = nullptr;
    return S_OK;
  }
  HRESULT STDMETHODCALLTYPE SetFocus() override {
    ::SetFocus(edit && IsWindowVisible(edit) ? edit : toggle);
    return S_OK;
  }
  HRESULT STDMETHODCALLTYPE QueryFocus(HWND *hwnd) override {
    if (!hwnd)
      return E_POINTER;
    *hwnd = GetFocus();
    return S_OK;
  }
  HRESULT STDMETHODCALLTYPE GetWindow(HWND *hwnd) override {
    if (!hwnd)
      return E_POINTER;
    *hwnd = pane;
    return S_OK;
  }
  HRESULT STDMETHODCALLTYPE ContextSensitiveHelp(BOOL) override { return E_NOTIMPL; }
  HRESULT STDMETHODCALLTYPE SetSite(IUnknown *s) override {
    if (s)
      s->AddRef();
    if (site)
      site->Release();
    site = s;
    return S_OK;
  }
  HRESULT STDMETHODCALLTYPE GetSite(REFIID iid, void **out) override {
    if (!site)
      return E_FAIL;
    return site->QueryInterface(iid, out);
  }
  HRESULT STDMETHODCALLTYPE TranslateAccelerator(MSG *msg) override {
    IPreviewHandlerFrame *frame = nullptr;
    if (FAILED(GetSite(IID_PPV_ARGS(&frame))))
      return S_FALSE;
    auto hr = frame->TranslateAccelerator(msg);
    frame->Release();
    return hr;
  }
};
class Factory final : public IClassFactory {
  LONG refs = 1;

public:
  Factory() { InterlockedIncrement(&objects); }
  ~Factory() { InterlockedDecrement(&objects); }
  HRESULT STDMETHODCALLTYPE QueryInterface(REFIID iid, void **out) override {
    if (!out)
      return E_POINTER;
    *out = nullptr;
    if (iid != IID_IUnknown && iid != IID_IClassFactory)
      return E_NOINTERFACE;
    *out = this;
    AddRef();
    return S_OK;
  }
  ULONG STDMETHODCALLTYPE AddRef() override { return InterlockedIncrement(&refs); }
  ULONG STDMETHODCALLTYPE Release() override {
    LONG n = InterlockedDecrement(&refs);
    if (!n)
      delete this;
    return n;
  }
  HRESULT STDMETHODCALLTYPE LockServer(BOOL lock) override {
    if (lock)
      InterlockedIncrement(&objects);
    else
      InterlockedDecrement(&objects);
    return S_OK;
  }
  HRESULT STDMETHODCALLTYPE CreateInstance(IUnknown *outer, REFIID iid, void **out) override {
    if (outer)
      return CLASS_E_NOAGGREGATION;
    auto obj = new (std::nothrow) Viewer();
    if (!obj)
      return E_OUTOFMEMORY;
    HRESULT hr = obj->QueryInterface(iid, out);
    obj->Release();
    return hr;
  }
};
extern "C" HRESULT WINAPI DllGetClassObject(REFCLSID cls, REFIID iid, void **out) {
  if (cls != handler)
    return CLASS_E_CLASSNOTAVAILABLE;
  auto f = new (std::nothrow) Factory();
  if (!f)
    return E_OUTOFMEMORY;
  auto hr = f->QueryInterface(iid, out);
  f->Release();
  return hr;
}
extern "C" HRESULT WINAPI DllCanUnloadNow() {
  return InterlockedCompareExchange(&objects, 0, 0) ? S_FALSE : S_OK;
}
