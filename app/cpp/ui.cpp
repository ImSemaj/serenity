#include "ui.h"
#include <QAbstractNativeEventFilter>
#include <QClipboard>
#include <QCryptographicHash>
#include <QElapsedTimer>
#include <QFontDatabase>
#include <QGuiApplication>
#include <QIcon>
#include <QImage>
#include <QLocalServer>
#include <QLocalSocket>
#include <QOpenGLContext>
#include <QOpenGLFunctions>
#include <QOpenGLFramebufferObject>
#include <QQmlApplicationEngine>
#include <QQmlContext>
#include <QQuickOpenGLUtils>
#include <QQuickWindow>
#include <QScreen>
#include <QStandardPaths>
#include <QThread>
#include <QTimer>
#include <QUrlQuery>
#include <clocale>
#include <mpv/client.h>
#include <mpv/render_gl.h>
#ifdef Q_OS_LINUX
#include <QDBusConnection>
#include <QDBusMessage>
#include <QDBusReply>
#endif
#ifdef Q_OS_WIN
#include <windows.h>
#include <dwmapi.h>
#include <shobjidl_core.h>
#endif

extern "C" {
void core_call(const char *method, const char *args, quint64 id);
bool core_claim();
void core_open();
void *core_start_player();
void core_surface_ready();
unsigned char *core_picture(const char *name, unsigned width, size_t *length);
void core_free(unsigned char *data, size_t length);
void core_close();
}

static Core *core = nullptr;
static mpv_handle *player = nullptr;

// Both of these are called from the core's own threads.
extern "C" void ui_event(const char *name, const char *details) {
    if (core) QMetaObject::invokeMethod(core, "heard", Qt::QueuedConnection, Q_ARG(QString, QString::fromUtf8(name)), Q_ARG(QString, QString::fromUtf8(details)));
}
extern "C" void ui_reply(quint64 id, const char *answer) {
    if (core) QMetaObject::invokeMethod(core, "reply", Qt::QueuedConnection, Q_ARG(quint64, id), Q_ARG(QString, QString::fromUtf8(answer)));
}

Core::Core(QObject *parent) : QObject(parent) {}

void Core::ask(const QString &method, const QString &args, const QJSValue &answer) {
    const quint64 id = next++;
    if (answer.isCallable()) waiting.insert(id, answer);
    core_call(method.toUtf8().constData(), args.toUtf8().constData(), id);
}

void Core::reply(quint64 id, const QString &answer) {
    QJSValue callback = waiting.take(id);
    if (!callback.isCallable()) return;
    const QJSValue result = callback.call({QJSValue(answer)});
    if (result.isError()) qWarning().noquote() << "Screen:" << result.toString() << result.property("stack").toString();
}

void Core::copy(const QString &text) {
    QGuiApplication::clipboard()->setText(text);
}

void Core::keepAwake(bool wanted) {
    if (awake == wanted) return;
    awake = wanted;
#if defined(Q_OS_LINUX)
    const auto call = [&](const char *method, const QVariantList &args) {
        auto message = QDBusMessage::createMethodCall("org.freedesktop.ScreenSaver", "/org/freedesktop/ScreenSaver", "org.freedesktop.ScreenSaver", method);
        message.setArguments(args);
        return message;
    };
    if (wanted) {
        const QDBusReply<uint> reply = QDBusConnection::sessionBus().call(call("Inhibit", {"Serenity", "Playing a video"}), QDBus::Block, 500);
        cookie = reply.isValid() ? reply.value() : 0;
    } else if (cookie) {
        QDBusConnection::sessionBus().send(call("UnInhibit", {cookie}));
        cookie = 0;
    }
#elif defined(Q_OS_WIN)
    SetThreadExecutionState(wanted ? ES_CONTINUOUS | ES_DISPLAY_REQUIRED | ES_SYSTEM_REQUIRED : ES_CONTINUOUS);
#endif
}

#ifdef Q_OS_WIN
/**
 * Decides which part of the window is drawn on.
 *
 * Windows makes a maximized window reach past the screen by the width of its frame, so that part is left out.
 *
 * When OpenGL covers a whole screen, graphics drivers take that screen over. With HDR on, that switches it to another mode and back:
 * black for seconds, each time. So the last row of pixels is never part of it, and stays black.
 */
class Frame : public QObject, public QAbstractNativeEventFilter {
public:
    explicit Frame(HWND window) : window(window) {}
    bool nativeEventFilter(const QByteArray &, void *message, qintptr *result) override {
        const auto *asked = static_cast<MSG *>(message);
        if (asked->hwnd != window) return false;
        if (asked->message == WM_WINDOWPOSCHANGING && straight) {
            auto *place = reinterpret_cast<WINDOWPOS *>(asked->lParam);
            if (place->flags & SWP_NOSIZE) return false;
            // First Qt puts it somewhere, and what comes after that is the maximizing.
            const bool maximizing = placed && place->flags & stateChanged;
            if (!(place->flags & stateChanged)) placed = true;
            RECT area = screen().rcWork;
            if (maximizing) area = {area.left - overhang.left, area.top - overhang.top, area.right + overhang.right, area.bottom + overhang.bottom};
            place->x = area.left;
            place->y = area.top;
            place->cx = area.right - area.left;
            place->cy = area.bottom - area.top;
            return false;
        }
        if (asked->message == WM_NCCALCSIZE && asked->wParam) {
            RECT &area = reinterpret_cast<NCCALCSIZE_PARAMS *>(asked->lParam)->rgrc[0];
            MONITORINFO screen{};
            screen.cbSize = sizeof(screen);
            if (!GetMonitorInfoW(MonitorFromRect(&area, MONITOR_DEFAULTTONEAREST), &screen)) return false;
            if (IsZoomed(window)) area = screen.rcWork;
            covers = EqualRect(&area, &screen.rcMonitor);
            if (covers) area.bottom -= 1;
            *result = 0;
            return true;
        }
        if (asked->message == WM_NCPAINT && covers) {
            RECT all;
            GetWindowRect(window, &all);
            const RECT row{0, all.bottom - all.top - 1, all.right - all.left, all.bottom - all.top};
            const HDC paint = GetWindowDC(window);
            FillRect(paint, &row, static_cast<HBRUSH>(GetStockObject(BLACK_BRUSH)));
            ReleaseDC(window, paint);
            *result = 0;
            return true;
        }
        return false;
    }

    /**
     * Qt leaves fullscreen by making the window small and then maximizing it, and Windows animates that, with the desktop behind it.
     * This makes it go straight to its maximized place. `change` is what Qt does.
     */
    template <typename Change> void switchFullscreen(bool on, bool maximized, Change change) {
        WINDOWPLACEMENT now{};
        now.length = sizeof(now);
        GetWindowPlacement(window, &now);
        if (on && IsZoomed(window)) {
            normal = now.rcNormalPosition;
            // A maximized window reaches past the screen by the width of its frame, and Qt counts on that.
            RECT all;
            GetWindowRect(window, &all);
            const RECT area = screen().rcWork;
            overhang = {area.left - all.left, area.top - all.top, all.right - area.right, all.bottom - area.bottom};
        }
        straight = !on && maximized && !IsRectEmpty(&normal);
        placed = false;
        animate(false);
        change();
        if (straight) {
            straight = false;
            // Windows would take the last place it had for its size when it isn't maximized.
            GetWindowPlacement(window, &now);
            now.rcNormalPosition = normal;
            SetWindowPlacement(window, &now);
        }
        QTimer::singleShot(500, this, [this] { animate(true); });
    }

private:
    MONITORINFO screen() const {
        MONITORINFO found{};
        found.cbSize = sizeof(found);
        GetMonitorInfoW(MonitorFromWindow(window, MONITOR_DEFAULTTONEAREST), &found);
        return found;
    }
    void animate(bool on) {
        const BOOL off = !on;
        DwmSetWindowAttribute(window, DWMWA_TRANSITIONS_FORCEDISABLED, &off, sizeof(off));
    }

    HWND window;
    RECT normal{}, overhang{};
    bool covers = false, straight = false, placed = false;
    // Windows sets this when a window is maximized or restored, but its headers don't name it.
    static constexpr UINT stateChanged = 0x8000;
};
static Frame *frame = nullptr;
#endif

void Core::setFullscreen(QWindow *window, bool on) {
    const Qt::WindowStates states = window->windowStates().setFlag(Qt::WindowMinimized, false).setFlag(Qt::WindowFullScreen, on);
#ifdef Q_OS_WIN
    frame->switchFullscreen(on, states.testFlag(Qt::WindowMaximized), [&] { window->setWindowStates(states); });
#else
    window->setWindowStates(states);
#endif
}

void Core::minimize(QWindow *window) {
    window->setWindowStates(window->windowStates().setFlag(Qt::WindowMinimized));
}

void Core::setMaximized(QWindow *window, bool on) {
    window->setWindowStates(on ? Qt::WindowMaximized : Qt::WindowNoState);
}

void Core::setGraphics(const QString &name) {
    card = name;
    emit graphicsChanged();
}

QString Core::desktop() const {
#ifdef Q_OS_WIN
    return QSysInfo::prettyProductName() + ", Qt " + qVersion();
#else
    const QString name = qEnvironmentVariable("XDG_CURRENT_DESKTOP"), version = qEnvironmentVariable("KDE_SESSION_VERSION");
    QStringList parts{QSysInfo::kernelType(), name + (name == "KDE" && !version.isEmpty() ? " Plasma " + version : QString()), QGuiApplication::platformName(), QStringLiteral("Qt ") + qVersion()};
    parts.removeAll(QString());
    return parts.join(", ");
#endif
}

double Core::refreshRate(QWindow *window) const {
    return window->screen() ? window->screen()->refreshRate() : 0;
}

void Core::show(const QByteArray &token) {
    if (!window) return;
    if (!token.isEmpty()) qputenv("XDG_ACTIVATION_TOKEN", token);
    if (window->windowStates().testFlag(Qt::WindowMinimized)) window->setWindowStates(window->windowStates().setFlag(Qt::WindowMinimized, false));
    window->raise();
    window->requestActivate();
}

void Core::watch(QWindow *window) {
    this->window = window;
    window->installEventFilter(this);
#ifdef Q_OS_WIN
    // Windows only snaps, animates and shades windows with a frame. This one counts as having one, and Qt keeps it from being drawn.
    const HWND handle = reinterpret_cast<HWND>(window->winId());
    frame = new Frame(handle);
    qApp->installNativeEventFilter(frame);
    SetWindowLongPtrW(handle, GWL_STYLE, GetWindowLongPtrW(handle, GWL_STYLE) | WS_CAPTION | WS_THICKFRAME | WS_MINIMIZEBOX | WS_MAXIMIZEBOX);
    SetWindowPos(handle, nullptr, 0, 0, 0, 0, SWP_FRAMECHANGED | SWP_NOMOVE | SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE);
#endif
}

bool Core::eventFilter(QObject *object, QEvent *event) {
    if (event->type() == QEvent::Wheel) {
        const auto *wheel = static_cast<QWheelEvent *>(event);
        touchpad = wheel->phase() != Qt::NoScrollPhase && !wheel->pixelDelta().isNull();
    }
    return QObject::eventFilter(object, event);
}

void Core::quit() {
    QCoreApplication::quit();
}

namespace {

class Drawing : public QQuickFramebufferObject::Renderer {
public:
    explicit Drawing(Video *item) : item(item) {}
    ~Drawing() override {
        if (context) mpv_render_context_free(context);
    }

    QOpenGLFramebufferObject *createFramebufferObject(const QSize &size) override {
        if (!context && player) {
            mpv_opengl_init_params gl{[](void *, const char *name) { return reinterpret_cast<void *>(QOpenGLContext::currentContext()->getProcAddress(name)); }, nullptr};
            const auto *card = reinterpret_cast<const char *>(QOpenGLContext::currentContext()->functions()->glGetString(GL_RENDERER));
            QMetaObject::invokeMethod(core, "setGraphics", Qt::QueuedConnection, Q_ARG(QString, QString::fromLatin1(card)));
            void *wayland = nullptr;
#if defined(Q_OS_LINUX) && QT_VERSION >= QT_VERSION_CHECK(6, 5, 0) && QT_CONFIG(wayland)
            // Lets Intel and AMD cards hand decoded frames straight to the screen.
            if (auto *native = qGuiApp->nativeInterface<QNativeInterface::QWaylandApplication>()) wayland = native->display();
#endif
            mpv_render_param params[] = {
                {MPV_RENDER_PARAM_API_TYPE, const_cast<char *>(MPV_RENDER_API_TYPE_OPENGL)},
                {MPV_RENDER_PARAM_OPENGL_INIT_PARAMS, &gl},
                {wayland ? MPV_RENDER_PARAM_WL_DISPLAY : MPV_RENDER_PARAM_INVALID, wayland},
                {MPV_RENDER_PARAM_INVALID, nullptr},
            };
            const int error = mpv_render_context_create(&context, player, params);
            if (error < 0) {
                qWarning("mpv can’t draw here: %s", mpv_error_string(error));
                context = nullptr;
            } else {
                mpv_render_context_set_update_callback(context, [](void *item) { QMetaObject::invokeMethod(static_cast<Video *>(item), "update", Qt::QueuedConnection); }, item);
                QObject::connect(item->window(), &QQuickWindow::frameSwapped, item, [this] { if (context) mpv_render_context_report_swap(context); }, Qt::DirectConnection);
                core_surface_ready();
            }
        }
        return Renderer::createFramebufferObject(size);
    }

    void render() override {
        if (!context) return;
        QOpenGLFramebufferObject *surface = framebufferObject();
        mpv_opengl_fbo target{static_cast<int>(surface->handle()), surface->width(), surface->height(), 0};
        int flip = 0;
        // Qt decides when frames are shown, so mpv shouldn't hold up the screens.
        int block = 0;
        mpv_render_param params[] = {{MPV_RENDER_PARAM_OPENGL_FBO, &target}, {MPV_RENDER_PARAM_FLIP_Y, &flip}, {MPV_RENDER_PARAM_BLOCK_FOR_TARGET_TIME, &block}, {MPV_RENDER_PARAM_INVALID, nullptr}};
        QQuickOpenGLUtils::resetOpenGLState();
        mpv_render_context_render(context, params);
        QQuickOpenGLUtils::resetOpenGLState();
    }

private:
    Video *item;
    mpv_render_context *context = nullptr;
};

class Picture : public QQuickImageResponse, public QRunnable {
public:
    explicit Picture(QString id) : id(std::move(id)) { setAutoDelete(false); }

    void run() override {
        if (!cancelled) {
            const qsizetype mark = id.indexOf('?');
            const unsigned width = QUrlQuery(id.mid(mark + 1)).queryItemValue("w").toUInt();
            size_t length = 0;
            if (unsigned char *data = core_picture(id.left(mark).toUtf8().constData(), mark < 0 ? 0 : width, &length)) {
                image.loadFromData(data, static_cast<int>(length));
                core_free(data, length);
            }
        }
        emit finished();
    }
    void cancel() override { cancelled = true; }
    QQuickTextureFactory *textureFactory() const override { return QQuickTextureFactory::textureFactoryForImage(image); }
    QString errorString() const override { return image.isNull() ? QStringLiteral("no picture") : QString(); }

private:
    QString id;
    QImage image;
    std::atomic_bool cancelled = false;
};

} // namespace

Video::Video(QQuickItem *parent) : QQuickFramebufferObject(parent) {}
QQuickFramebufferObject::Renderer *Video::createRenderer() const {
    return new Drawing(const_cast<Video *>(this));
}

Art::Art() {
    pool.setMaxThreadCount(8);
}
QQuickImageResponse *Art::requestImageResponse(const QString &id, const QSize &) {
    auto *picture = new Picture(id);
    pool.start(picture);
    return picture;
}

static void includeResources() {
    Q_INIT_RESOURCE(all);
}

/** Where a second copy finds the first one. Each folder with settings has its own. */
static QString doorOf(const char *folder) {
    const QString name = "serenity-" + QString::fromLatin1(QCryptographicHash::hash(folder, QCryptographicHash::Sha256).toHex().left(16));
#ifdef Q_OS_WIN
    return name;
#else
    return QStandardPaths::writableLocation(QStandardPaths::RuntimeLocation) + "/" + name;
#endif
}

/** Asks the copy that's already open to come forward. False when there is none, and this one is it. */
static bool openElsewhere(const QString &door, const QByteArray &token) {
    QElapsedTimer waited;
    waited.start();
    while (!core_claim()) {
        QLocalSocket other;
        other.connectToServer(door);
        if (other.waitForConnected(500)) {
#ifdef Q_OS_WIN
            AllowSetForegroundWindow(ASFW_ANY); // Only what was just opened may do this, so it passes it on.
#endif
            other.write(token + '\n');
            if (other.waitForReadyRead(2000)) return true;
        }
        // It doesn't answer while it closes. That's over soon, and then it's this one's turn.
        if (waited.elapsed() > 10000) return true;
        QThread::msleep(100);
    }
    return false;
}

/** Listens for other copies. */
static void answerTheDoor(QLocalServer &server, const QString &door) {
    server.setSocketOptions(QLocalServer::UserAccessOption);
    QObject::connect(&server, &QLocalServer::newConnection, &server, [&server] {
        while (QLocalSocket *other = server.nextPendingConnection()) {
            QObject::connect(other, &QLocalSocket::disconnected, other, &QObject::deleteLater);
            const auto hear = [other] {
                if (!other->canReadLine()) return;
                core->show(other->readLine().trimmed());
                other->write("1");
                other->disconnectFromServer();
            };
            QObject::connect(other, &QLocalSocket::readyRead, other, hear);
            hear();
        }
    });
    QLocalServer::removeServer(door); // Left behind by a crash. Nobody else can be listening there.
    if (!server.listen(door)) qWarning() << "Another copy won’t find this one:" << server.errorString();
}

extern "C" int ui_run(int argc, const char *const *argv, const char *folder) {
    const QByteArray token = qgetenv("XDG_ACTIVATION_TOKEN"); // Qt uses it up.
    includeResources();
    // Once a picture is on the graphics card, there's no use for a second copy in memory.
    qputenv("QSG_TRANSIENT_IMAGES", "1");
    // mpv draws with OpenGL, so the rest of the window has to as well.
    QQuickWindow::setGraphicsApi(QSGRendererInterface::OpenGL);
    QGuiApplication app(argc, const_cast<char **>(argv));
    std::setlocale(LC_NUMERIC, "C"); // mpv needs this, and Qt just changed it.
#ifdef Q_OS_WIN
    // The same name as the shortcut's, so a pinned one and the open window share a place in the taskbar.
    SetCurrentProcessExplicitAppUserModelID(L"ImSemaj.SerenityRust");
#endif
    app.setApplicationName("Serenity");
    app.setDesktopFileName("serenity-rust");
    app.setWindowIcon(QIcon(":/assets/icon.png"));
    for (const char *weight : {"Regular", "Medium", "SemiBold"}) QFontDatabase::addApplicationFont(QStringLiteral(":/assets/fonts/AlbertSans-%1.ttf").arg(weight));
    QFont font("Albert Sans");
    font.setPixelSize(16);
    font.setHintingPreference(QFont::PreferNoHinting);
    app.setFont(font);

    const QString door = doorOf(folder);
    if (openElsewhere(door, token)) return 0;
    core_open();
    core = new Core; // Never deleted: the core’s threads can still be talking to it while everything closes.
    player = static_cast<mpv_handle *>(core_start_player());
    qmlRegisterSingletonInstance("Serenity", 1, 0, "Core", core);
    qmlRegisterType<Video>("Serenity", 1, 0, "Video");

    int code = 1;
    {
        QLocalServer server;
        answerTheDoor(server, door);
        QQmlApplicationEngine engine;
        engine.addImageProvider("art", new Art);
        engine.load(QUrl("qrc:/qml/Main.qml"));
        if (!engine.rootObjects().isEmpty()) code = app.exec();
        server.close();
        core_close();
        // The window goes before mpv does, because it holds what mpv draws on.
    }
    return code;
}
