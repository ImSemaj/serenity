import QtQuick
import QtQuick.Window
import Serenity
import "words.js" as Words

Window {
    id: app
    width: 1440
    height: 900
    minimumWidth: 860
    minimumHeight: 560
    title: player.open && player.now ? player.now.title : "Serenity"
    color: Theme.ground
    flags: Qt.Window | Qt.FramelessWindowHint

    property var account: null
    property bool ready: false
    property var settings: null
    property var trail: []
    property var notice: null
    readonly property alias playerOpen: player.open
    readonly property bool isFullscreen: visibility === Window.FullScreen
    readonly property var screen_: trail.length ? trail[trail.length - 1] : null
    readonly property string at: screen_ ? screen_.at : ""
    /* Fullscreen already before something played, so it stays that way afterwards. */
    property bool stayFullscreen: false
    property int asked: 0
    property int changes: 0
    property int serial: 0
    property string shaded
    signal refresh
    signal sourcesChanged

    function ask(method, args, then) { Core.ask(method, JSON.stringify(args), then ? text => then(JSON.parse(text)) : undefined) }
    function say(what) { notice = what; hush.interval = what.second ? 45000 : what.button ? 14000 : 7000; if (what.stay) hush.stop(); else hush.restart() }
    function fail(answer) { if (answer.code === "signed-out") signedOut(); else say({ text: answer.message }) }

    // Pages
    function go(screen) { screen.key = ++serial; trail = screen.at === "home" ? [trail.length && trail[0].at === "home" ? trail[0] : screen] : trail.concat([screen]) }
    /* Always the first one, and it stays loaded behind the others. */
    function homePage() { const first = pages.itemAt(0); return first && first.spec && first.spec.at === "home" ? first.item : null }
    function back() { if (trail.length > 1) { trail = trail.slice(0, -1); content.forceActiveFocus() } }
    function open(title) { const id = title.kind === "Episode" ? title.showId || title.id : title.id; go({ at: "details", id, title }) }
    function openEpisode(title) { go({ at: "details", id: title.id, title }) }
    function openLibrary(library, sort) { go({ at: "library", library, sort: sort || null }) }
    function find(term) {
        if (at === "search") { if (term.trim()) pages.itemAt(trail.length - 1).item.term = screen_.term = term; else back() }
        else if (term.trim()) go({ at: "search", term })
    }

    // Settings
    function loadSettings(then) { const edit = changes; ask("settings", {}, answer => { if (answer.ok && edit === app.changes) app.settings = answer.value; if (then) then(); if (app.account) app.checkLibraries() }) }
    /* The page opens with the libraries from last time. New, renamed and removed ones follow once the server answers. */
    function checkLibraries() {
        const edit = changes
        ask("settings", { again: true }, answer => {
            if (!answer.ok || edit !== app.changes || Words.same(app.settings, answer.value)) return
            app.settings = answer.value
            app.sourcesChanged()
        })
    }
    function changeSettings(change) {
        const next = Object.assign({}, settings, change), used = all => JSON.stringify(all.libraries.filter(each => each.used).map(each => each.id).sort())
        const other = next.source !== settings.source || used(next) !== used(settings)
        changes++
        settings = next
        // Order and visibility show right away. A different choice of titles has to come from the server.
        ask("save-settings", { settings: next }, answer => { if (!answer.ok) app.fail(answer); else if (other) app.sourcesChanged() })
    }
    function changeSort(library, sort) { changeSettings(library ? { libraries: settings.libraries.map(each => each.id === library ? Object.assign({}, each, { sort }) : each) } : { sort }) }
    onSettingsChanged: {
        if (!settings) return
        Theme.scale = ({ small: 0.82, medium: 1, large: 1.2 })[settings.size]
        const fixed = ({ dark: "#0b0c0e", black: "#000000" })[settings.background]
        if (fixed) { Theme.ground = fixed; shaded = "" }
    }
    /* Tints the whole window with a deep shade of this picture. */
    function shade(image) {
        if (!image || !settings || settings.background !== "artwork" || shaded === image) return
        shaded = image
        ask("shade", { image }, answer => { if (answer.ok && answer.value && app.shaded === image && app.settings.background === "artwork") Theme.ground = answer.value })
    }

    property var updates: null
    function loadUpdates() { ask("updates", {}, answer => { if (answer.ok) app.updates = answer.value }) }
    function restart() { ask("restart", {}, () => app.close()) }

    /* The report on screen: "failed" or "last", once it has loaded. */
    property var report: null
    function showReport(which) { ask("diagnostics", {}, answer => { if (!answer.ok) fail(answer); else if (answer.value[which]) report = answer.value[which] }) }

    // Account
    function signedIn(who) { account = who; loadSettings(() => { app.trail = []; app.go({ at: "home" }) }) }
    function signedOut() { player.leaving = false; player.open = false; account = null; trail = [] }
    function signOut() { ask("sign-out", {}, () => app.signedOut()) }

    // Playing
    function play(title, fromStart, picks) {
        notice = null
        report = null
        const mine = ++asked
        openPlayer(title)
        ask("play", { title, fromStart: fromStart === true, picks: picks || {} }, answer => {
            if (answer.ok || mine !== app.asked) return
            app.closePlayer()
            if (answer.code === "signed-out") return app.signedOut()
            app.say({ text: answer.message, button: "Try again", act: () => app.play(title, fromStart, picks), second: "Details", secondAct: () => app.showReport("failed") })
        })
    }
    function openPlayer(title) {
        if (!player.open) stayFullscreen = isFullscreen
        arrived.stop()
        giveUp.stop()
        late.stop()
        player.leaving = false
        player.now = null
        player.position = 0
        player.loading = title
        player.open = true
        // After the player covers the page, so the page is never seen changing size.
        if (!isFullscreen) covered.restart()
        player.forceActiveFocus()
    }
    Timer { id: covered; interval: 180; onTriggered: if (player.open && !player.leaving) Core.setFullscreen(app, true) }

    /* Leaving: hold the picture, let the window find its size underneath, then fade to the page. */
    function closePlayer() {
        if (!player.open || player.leaving) return
        covered.stop()
        player.leaving = true
        ask("hold", {})
        if (!isFullscreen || stayFullscreen) return reveal()
        giveUp.restart()
        late.restart()
        Core.setFullscreen(app, false)
    }
    // Without a panel on screen, the window keeps its size and there's nothing to wait for but this.
    Timer { id: giveUp; interval: 160; onTriggered: app.reveal() }
    Timer { id: arrived; interval: 30; onTriggered: app.reveal() }
    function reveal() {
        arrived.stop()
        giveUp.stop()
        if (!player.leaving) return
        player.open = false
        content.forceActiveFocus()
        ended.restart()
    }
    // The picture goes only after it has faded. Something newer that's playing by then is left alone.
    Timer { id: ended; interval: 200; onTriggered: if (!player.open) { player.leaving = false; app.ask("stop", {}) } }
    // A title can end while the desktop is still busy going fullscreen, and that answer then comes too late.
    Timer { id: late; interval: 1500 }
    function undoLate() { if (late.running && (player.leaving || !player.open) && app.visibility === Window.FullScreen) Core.setFullscreen(app, false) }
    function toggleMaximized() { Core.setMaximized(app, visibility !== Window.Maximized) }
    function toggleFullscreen() { if (!player.leaving) { late.stop(); covered.stop(); stayFullscreen = false; Core.setFullscreen(app, !isFullscreen) } }

    Connections {
        target: Core
        function onHeard(name, text) {
            const details = JSON.parse(text)
            if (name === "playing") {
                if (!player.open || player.leaving) return
                // The next episode starting by itself.
                player.now = details
                player.loading = details.item
                if (!details.loaded || Math.abs(details.positionMs - player.position) > 1500) player.position = details.positionMs
            } else if (name === "time") { player.position = details.positionMs; player.buffered = details.bufferedMs }
            else if (name === "ended") {
                if (details.following) { if (player.now && player.now.next) player.loading = player.now.next; player.now = null; return }
                if (details.problem) app.say({ text: details.problem, button: details.retry ? "Try again" : "", act: () => app.play(details.retry), second: "Details", secondAct: () => app.showReport("failed") })
                else if (player.open && player.now === null) return // Something newer is already on its way.
                app.closePlayer()
            } else if (name === "saved") {
                const place = Words.clock(details.positionMs), problem = details.hadProblem && app.notice ? app.notice.text + " " : ""
                const retry = app.notice && app.notice.act && details.hadProblem ? { button: app.notice.button, act: app.notice.act, second: app.notice.second, secondAct: app.notice.secondAct } : {}
                if (details.place === "server" && problem) app.say(Object.assign({ text: problem + "Your place was saved." }, retry))
                else if (details.place === "pc") app.say(Object.assign({ text: problem + "Your place is saved on this PC, and goes to Jellyfin when it’s back." }, retry))
                else if (details.place === "late" && app.notice && app.notice.waiting) app.say({ text: "Your place reached Jellyfin." })
                else if (details.place === "nowhere") app.say({ stay: true, waiting: true, text: "Your place isn’t saved yet: " + place + " in " + details.title + ". Serenity keeps trying while it’s open.", button: "Try now", act: () => app.refresh(), second: "Copy time", secondAct: () => Core.copy(place) })
            } else if (name === "changed") app.refresh()
            else if (name === "updates") app.loadUpdates()
            else if (name === "volume") player.heardVolume(details.level)
            else if (name === "press") {
                if (details.what === "stop") app.closePlayer()
                else if (details.what === "quit") app.close()
                else { if (app.visibility === Window.Minimized) Core.setFullscreen(app, player.open); app.raise(); app.requestActivate() }
            }
            else if (name === "warning") app.say({ text: details.message })
        }
    }

    Component.onCompleted: {
        ask("window", {}, answer => {
            const place = answer.value
            if (place && place.width) { app.width = place.width; app.height = place.height }
            Core.watch(app)
            if (!place || place.maximized !== false) app.showMaximized(); else app.showNormal()
            app.placed = true
            app.ask("opened", { what: "window" })
        })
        ask("account", {}, answer => {
            app.account = answer.value
            app.loadSettings(() => { app.ready = true; if (app.account) app.go({ at: "home" }) })
        })
        loadUpdates()
        ask("problems", {}, answer => { if (answer.ok && answer.value.length) app.say({ text: answer.value.join(" "), stay: true, button: "OK", act: () => {} }) })
    }
    property bool placed: false
    onWidthChanged: { Theme.width = width; if (giveUp.running) arrived.restart(); remember.restart() }
    onHeightChanged: { if (giveUp.running) arrived.restart(); remember.restart() }
    onVisibilityChanged: { Qt.callLater(undoLate); remember.restart() }
    property size normal: Qt.size(1440, 900)
    Timer {
        id: remember
        interval: 800
        onTriggered: {
            if (!app.placed || app.isFullscreen || app.visibility === Window.Minimized || app.visibility === Window.Hidden) return
            if (app.visibility === Window.Windowed) app.normal = Qt.size(app.width, app.height)
            app.ask("save-window", { width: app.normal.width, height: app.normal.height, maximized: app.visibility === Window.Maximized })
        }
    }
    Timer { id: hush; interval: 7000; onTriggered: app.notice = null }

    Shortcut { sequence: "Ctrl+F"; enabled: !player.open && app.account !== null; onActivated: search.forceActiveFocus() }
    Shortcut { sequence: "Ctrl+,"; enabled: !player.open && app.account !== null; onActivated: if (app.at !== "settings") app.go({ at: "settings" }) }
    Shortcut { sequence: "F11"; enabled: !player.open; onActivated: app.toggleFullscreen() }
    Shortcut { sequence: "Esc"; enabled: !player.open; onActivated: if (app.report) app.report = null; else app.back() }
    Shortcut { sequence: "Ctrl+Q"; onActivated: app.close() }
    onClosing: close => { close.accepted = false; player.open = false; app.hide(); Core.quit() }

    FocusScope {
        id: content
        anchors.fill: parent
        // Hidden while something plays, so nothing is drawn behind the video.
        visible: player.opacity < 1
        focus: true

        // Pages opened earlier stay as they were, so going back returns to the same spot.
        Repeater {
            id: pages
            model: ListModel { id: stack }
            Loader {
                id: slot
                required property int index
                required property int key
                readonly property var spec: app.trail.find(each => each.key === key) || slot.kept
                property var kept
                anchors.fill: parent
                visible: index === stack.count - 1
                Component.onCompleted: {
                    kept = app.trail.find(each => each.key === key)
                    const props = ({ home: {}, settings: {}, library: { library: kept.library || null, visitSort: kept.sort || null }, search: { term: kept.term }, details: { itemId: kept.id, preview: kept.title } })[kept.at]
                    setSource(({ home: "HomePage.qml", settings: "SettingsPage.qml", library: "LibraryPage.qml", search: "LibraryPage.qml", details: "DetailsPage.qml" })[kept.at], props)
                }
            }
        }
        SignInPage { anchors.fill: parent; visible: app.ready && app.account === null }
        MouseArea { anchors.fill: parent; acceptedButtons: Qt.BackButton; onClicked: app.back() }

        // The top bar, which also moves the window.
        Item {
            id: top
            width: parent.width
            height: 64
            readonly property var page: stack.count && pages.itemAt(stack.count - 1) ? pages.itemAt(stack.count - 1).item : null
            Rectangle {
                width: parent.width
                height: 92
                opacity: top.page && top.page.scrolled ? 1 : 0
                Behavior on opacity { NumberAnimation { duration: 250 } }
                gradient: Gradient { GradientStop { position: 0; color: Theme.tint(1) } GradientStop { position: 0.55; color: Theme.tint(1) } GradientStop { position: 1; color: Theme.tint(0) } }
            }
            MouseArea { anchors.fill: parent; onPressed: app.startSystemMove(); onDoubleClicked: app.toggleMaximized() }
            Row {
                visible: app.account !== null && app.settings !== null
                x: Theme.edge - 1.2 * Theme.base
                anchors.verticalCenter: parent.verticalCenter
                spacing: 6
                Btn { kind: "plain"; on: app.at === "home"; weight: on ? Font.DemiBold : Font.Medium; text: "Home"; onClicked: app.go({ at: "home" }) }
                Btn { kind: "plain"; on: app.at === "library"; weight: on ? Font.DemiBold : Font.Medium; text: "Libraries"; onClicked: app.go({ at: "library" }) }
            }
            Row {
                anchors { right: parent.right; rightMargin: 14; verticalCenter: parent.verticalCenter }
                spacing: 6
                Field { id: search; visible: app.account !== null; width: Theme.fluid(150, 0.13 * Theme.width, 420); implicitHeight: 44; corner: 22; placeholderText: "Search"; background: Rectangle { radius: 22; color: Qt.rgba(0.03, 0.05, 0.07, 0.5); border.width: search.activeFocus ? 2 : 0; border.color: "#ffffff" } onTextEdited: app.find(text); Keys.onEscapePressed: { text = ""; if (app.at === "search") app.back(); content.forceActiveFocus() } Accessible.name: "Search your library" }
                Btn { visible: app.account !== null; kind: "bare"; round: true; icon: "gear"; iconSize: 24; tip: "Settings"; on: app.at === "settings"; onClicked: if (app.at !== "settings") app.go({ at: "settings" }) }
                Item { width: 10; height: 1 }
                Btn { kind: "bare"; round: true; icon: "minimize"; iconSize: 16; tip: "Minimize"; activeFocusOnTab: false; onClicked: app.showMinimized() }
                Btn { kind: "bare"; round: true; icon: "maximize"; iconSize: 14; tip: "Maximize"; activeFocusOnTab: false; onClicked: app.toggleMaximized() }
                Btn { kind: "bare"; round: true; icon: "close"; iconSize: 16; tip: "Close"; activeFocusOnTab: false; onClicked: app.close() }
            }
        }
    }
    // The stack follows the trail without rebuilding pages that are still in it.
    onTrailChanged: {
        if (at !== "search") search.text = ""
        else if (search.text !== screen_.term) search.text = screen_.term
        for (let at = 0; at < Math.max(trail.length, stack.count); at++) {
            if (at < trail.length && at < stack.count && stack.get(at).key === trail[at].key) continue
            if (stack.count > at) stack.remove(at, stack.count - at)
            for (const screen of trail.slice(at)) stack.append({ key: screen.key })
            return
        }
    }

    Player { id: player; anchors.fill: parent }
    Rectangle {
        anchors.fill: parent
        color: "#a0000000"
        opacity: app.report ? 1 : 0
        visible: opacity > 0
        Behavior on opacity { NumberAnimation { duration: 140 } }
        // Nothing behind it scrolls or gets clicked.
        MouseArea { anchors.fill: parent; hoverEnabled: true; onClicked: app.report = null; onWheel: wheel => wheel.accepted = true }
        Report {
            id: reportCard
            // A long one still fits in a small window.
            scale: Math.min(1, (parent.height - 40) / height, (parent.width - 40) / width)
            anchors.centerIn: parent
            property var kept
            Connections { target: app; function onReportChanged() { if (app.report) reportCard.kept = app.report } }
            about: app.report || kept || null
            heading: about && about.problem ? "What went wrong" : "Last playback"
        }
    }
    Toast { notice: app.notice; onGone: app.notice = null; anchors { bottom: parent.bottom; bottomMargin: player.open ? 150 : 20 } }

    // Edges to resize by, because the window has no frame of its own.
    Repeater {
        model: [[Qt.LeftEdge, Qt.SizeHorCursor], [Qt.RightEdge, Qt.SizeHorCursor], [Qt.TopEdge, Qt.SizeVerCursor], [Qt.BottomEdge, Qt.SizeVerCursor], [Qt.LeftEdge | Qt.TopEdge, Qt.SizeFDiagCursor], [Qt.RightEdge | Qt.BottomEdge, Qt.SizeFDiagCursor], [Qt.RightEdge | Qt.TopEdge, Qt.SizeBDiagCursor], [Qt.LeftEdge | Qt.BottomEdge, Qt.SizeBDiagCursor]]
        MouseArea {
            required property var modelData
            readonly property int edges: modelData[0]
            readonly property bool corner: (edges & (Qt.LeftEdge | Qt.RightEdge)) && (edges & (Qt.TopEdge | Qt.BottomEdge))
            enabled: app.visibility === Window.Windowed
            visible: enabled
            width: corner ? 12 : edges & (Qt.LeftEdge | Qt.RightEdge) ? 5 : app.width
            height: corner ? 12 : edges & (Qt.TopEdge | Qt.BottomEdge) ? 5 : app.height
            x: edges & Qt.RightEdge ? app.width - width : 0
            y: edges & Qt.BottomEdge ? app.height - height : 0
            cursorShape: modelData[1]
            onPressed: app.startSystemResize(edges)
        }
    }
}
