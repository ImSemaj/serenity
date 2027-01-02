#pragma once
#include <QHash>
#include <QJSValue>
#include <QQuickFramebufferObject>
#include <QQuickImageProvider>
#include <QThreadPool>
#include <QWindow>

/** The screens' side of the bridge. Asks the core for things, and hears what it has to say. */
class Core : public QObject {
    Q_OBJECT
    /** The graphics card, once something has been drawn. */
    Q_PROPERTY(QString graphics READ graphics NOTIFY graphicsChanged)
public:
    explicit Core(QObject *parent = nullptr);
    QString graphics() const { return card; }
    /** Which desktop and version of Qt this is. */
    Q_INVOKABLE QString desktop() const;
    /** The answer comes back as text, to be read as JSON. */
    Q_INVOKABLE void ask(const QString &method, const QString &args, const QJSValue &answer);
    Q_INVOKABLE void copy(const QString &text);
    /** Keeps the screen from turning off while something plays. */
    Q_INVOKABLE void keepAwake(bool awake);
    Q_INVOKABLE void quit();
    /** Adds or removes fullscreen and keeps the rest, so a maximized window is still one underneath. */
    Q_INVOKABLE void setFullscreen(QWindow *window, bool on);
    Q_INVOKABLE void setMaximized(QWindow *window, bool on);
    /** Also keeps the rest, so it comes back the way it was. */
    Q_INVOKABLE void minimize(QWindow *window);
    Q_INVOKABLE double refreshRate(QWindow *window) const;
    /** Call before showing it. Notices whether scrolling comes from a wheel or a touchpad, which need different speeds. */
    Q_INVOKABLE void watch(QWindow *window);
    Q_INVOKABLE bool fromTouchpad() const { return touchpad; }
    /** Brings the window forward. Wayland only allows that with a token from whatever was clicked. */
    void show(const QByteArray &token);
    bool eventFilter(QObject *object, QEvent *event) override;
signals:
    void graphicsChanged();
    void heard(const QString &name, const QString &details);
public slots:
    void setGraphics(const QString &name);
    void reply(quint64 id, const QString &answer);

private:
    QHash<quint64, QJSValue> waiting;
    QWindow *window = nullptr;
    quint64 next = 1;
    QString card;
    uint cookie = 0;
    bool awake = false;
    bool touchpad = false;
};

/** Where mpv draws, as an ordinary part of the window. */
class Video : public QQuickFramebufferObject {
    Q_OBJECT
public:
    explicit Video(QQuickItem *parent = nullptr);
    Renderer *createRenderer() const override;
};

/** Artwork, loaded and decoded away from the screens. */
class Art : public QQuickAsyncImageProvider {
public:
    Art();
    QQuickImageResponse *requestImageResponse(const QString &id, const QSize &size) override;

private:
    QThreadPool pool;
};
