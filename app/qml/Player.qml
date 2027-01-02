import QtQuick
import QtQuick.Controls.Basic
import Serenity
import "words.js" as Words

/* Video and its controls, in the same window as everything else. */
Rectangle {
    id: player
    property bool open: false
    property var now: null
    property var loading: null
    property real position: 0
    property real buffered: 0
    property bool controls: true
    property bool numbers: false
    property bool drawer: false
    property real volume: 100
    property bool muted: false
    readonly property bool loaded: now !== null && now.loaded
    readonly property var item: now ? now.item : loading
    readonly property bool episode: !!item && item.kind === "Episode"
    readonly property bool busy: audioMenu.visible || subtitleMenu.visible || drawer || seek.pressed || volumeArea.pressed
    readonly property bool showing: open && !leaving && (controls || busy || !loaded || now.paused)
    color: "#000000"
    /* On its way out: the picture stays while the window finds its size. */
    property bool leaving: false
    readonly property bool started: now !== null && now.started
    opacity: open ? 1 : 0
    visible: opacity > 0
    // Fades as one picture. Otherwise what is behind the cover would shine through it.
    layer.enabled: opacity > 0 && opacity < 1
    Behavior on opacity { NumberAnimation { duration: 170; easing.type: Easing.InOutQuad } }

    function wake() { controls = true; rest.restart() }
    function seekBy(ms) { if (loaded) { app.ask("seek", { by: ms }); wake() } }
    function setVolume(level, keep) { muted = false; volume = Math.max(0, Math.min(100, level)); if (keep) app.settings.volume = volume; app.ask("volume", { level: volume, muted: false, keep: keep === true }); wake() }
    /* Changed from outside, such as on the desktop's panel. */
    function heardVolume(level) { muted = false; volume = app.settings.volume = level; wake() }
    function toggleMute() { muted = !muted; app.ask("volume", { level: volume, muted }); wake() }
    function leave() { app.closePlayer() }
    onOpenChanged: {
        Core.keepAwake(open)
        if (open) { volume = app.settings.volume; wake(); forceActiveFocus() }
        else { audioMenu.close(); subtitleMenu.close() }
    }
    // Only once it can't be seen anymore.
    onVisibleChanged: if (!visible) { drawer = false; numbers = false; now = null; loading = null; position = 0; buffered = 0 }
    Timer { id: rest; interval: 2600; onTriggered: player.controls = false }

    Keys.onPressed: event => {
        event.accepted = true
        if (leaving) return
        switch (event.key) {
        case Qt.Key_Space: case Qt.Key_K: case Qt.Key_MediaPlay: case Qt.Key_MediaTogglePlayPause: app.ask("pause", {}); wake(); break
        case Qt.Key_Left: seekBy(-10000); break
        case Qt.Key_Right: seekBy(10000); break
        case Qt.Key_Up: setVolume(volume + 5, true); break
        case Qt.Key_Down: setVolume(volume - 5, true); break
        case Qt.Key_M: toggleMute(); break
        case Qt.Key_F: case Qt.Key_F11: app.toggleFullscreen(); break
        case Qt.Key_N: case Qt.Key_MediaNext: if (now && now.next) app.ask("next", {}); break
        case Qt.Key_Return: case Qt.Key_Enter: if (now && now.button) app.ask("skip", {}); break
        case Qt.Key_I: numbers = !numbers; break
        case Qt.Key_Escape: case Qt.Key_Back: if (drawer) drawer = false; else if (numbers) numbers = false; else leave(); break
        default: event.accepted = false
        }
    }

    Video { id: video; anchors.fill: parent }

    // What's coming, until the first picture is there. Never an empty window.
    Item {
        anchors.fill: parent
        opacity: player.started ? 0 : 1
        visible: opacity > 0
        Behavior on opacity { NumberAnimation { duration: 350 } }
        Rectangle { anchors.fill: parent; color: "#000000" }
        Art { anchors.fill: parent; opacity: 0.45; wanted: Theme.width; source: player.item ? player.item.images.backdrop || Words.wide(player.item) || "" : "" }
    }
    Spinner { anchors.centerIn: parent; running: player.open && !player.leaving && (player.now === null || player.now.waiting) }

    MouseArea {
        id: stage
        anchors.fill: parent
        hoverEnabled: true
        cursorShape: player.showing ? Qt.ArrowCursor : Qt.BlankCursor
        property point last
        onPositionChanged: mouse => { if (Math.abs(mouse.x - last.x) + Math.abs(mouse.y - last.y) > 3) { last = Qt.point(mouse.x, mouse.y); player.wake() } }
        onClicked: { player.forceActiveFocus(); if (player.drawer) player.drawer = false; else single.restart() }
        onDoubleClicked: { single.stop(); app.toggleFullscreen() }
        onWheel: wheel => player.setVolume(player.volume + (wheel.angleDelta.y > 0 ? 5 : -5), true)
        Timer { id: single; interval: 220; onTriggered: { app.ask("pause", {}); player.wake() } }
    }

    Item {
        id: overlay
        anchors.fill: parent
        opacity: player.showing ? 1 : 0
        visible: opacity > 0
        Behavior on opacity { NumberAnimation { duration: 220 } }

        Rectangle { width: parent.width; height: 190; gradient: Gradient { GradientStop { position: 0; color: "#b0000000" } GradientStop { position: 1; color: "#00000000" } } }
        Rectangle { width: parent.width; height: 280; anchors.bottom: parent.bottom; gradient: Gradient { GradientStop { position: 0; color: "#00000000" } GradientStop { position: 1; color: "#d0000000" } } }

        Row {
            x: Theme.edge - 14
            y: 22
            spacing: 14
            width: parent.width - 2 * Theme.edge
            Btn { kind: "bare"; round: true; implicitHeight: 48; icon: "left"; iconSize: 24; tip: "Back to Serenity"; onClicked: player.leave() }
            Column {
                anchors.verticalCenter: parent.verticalCenter
                width: parent.width - 80
                T { width: parent.width; text: player.item ? Words.nameOf(player.item) : ""; font.pixelSize: 1.25 * Theme.base; font.weight: Font.DemiBold }
                T { width: parent.width; visible: text !== ""; color: Theme.quiet; text: player.item ? (player.episode ? Words.place(player.item) + " · " + player.item.name : player.item.year || "") : "" }
            }
        }

        Column {
            visible: player.loaded
            anchors { left: parent.left; right: parent.right; bottom: parent.bottom; leftMargin: Theme.edge; rightMargin: Theme.edge; bottomMargin: 20 }
            spacing: 6
            Item {
                id: seek
                readonly property real length: player.now ? Math.max(1, player.now.durationMs) : 1
                readonly property bool pressed: seekArea.pressed
                readonly property real shown: pressed ? seekArea.wanted : player.position
                width: parent.width
                height: 34
                Rectangle { id: line; anchors.verticalCenter: parent.verticalCenter; width: parent.width; height: seekArea.containsMouse || seek.pressed ? 8 : 5; radius: height / 2; color: Qt.rgba(1, 1, 1, 0.25); Behavior on height { NumberAnimation { duration: 120 } }
                    Rectangle { height: parent.height; radius: parent.radius; color: Qt.rgba(1, 1, 1, 0.3); width: parent.width * Math.min(1, player.buffered / seek.length) }
                    Repeater {
                        // Where the intro, recap and credits are.
                        model: player.now ? player.now.segments : []
                        Rectangle { required property var modelData; height: parent.height; color: "#8fd0b0"; opacity: 0.75; x: line.width * Math.min(1, modelData.startMs / seek.length); width: line.width * Math.max(0, Math.min(seek.length, modelData.endMs) - modelData.startMs) / seek.length }
                    }
                    Rectangle { height: parent.height; radius: parent.radius; width: parent.width * Math.min(1, seek.shown / seek.length) }
                }
                Rectangle { width: 16; height: 16; radius: 8; anchors.verticalCenter: parent.verticalCenter; x: line.width * Math.min(1, seek.shown / seek.length) - 8; visible: seekArea.containsMouse || seek.pressed }
                Rectangle {
                    visible: seekArea.containsMouse || seek.pressed
                    width: tip.implicitWidth + 20; height: 32; radius: 8; color: "#e01b232b"
                    x: Math.max(0, Math.min(parent.width - width, seekArea.mouseX - width / 2)); y: -32
                    T { id: tip; anchors.centerIn: parent; text: Words.clock(seekArea.timeAt(seekArea.mouseX)); font.weight: Font.Medium }
                }
                MouseArea {
                    id: seekArea
                    property real wanted: 0
                    anchors.fill: parent
                    hoverEnabled: true
                    cursorShape: Qt.PointingHandCursor
                    function timeAt(x) { return Math.max(0, Math.min(1, x / width)) * seek.length }
                    onPressed: mouse => wanted = timeAt(mouse.x)
                    onPositionChanged: mouse => { player.wake(); if (pressed) { wanted = timeAt(mouse.x); if (!drag.running) drag.start() } }
                    onReleased: mouse => { drag.stop(); wanted = timeAt(mouse.x); player.position = wanted; app.ask("seek", { to: wanted }); player.forceActiveFocus() }
                    Timer { id: drag; interval: 120; onTriggered: app.ask("seek", { to: seekArea.wanted, quick: true }) }
                }
            }
            Item {
                width: parent.width
                height: 52
                Row {
                    x: -12
                    spacing: 4
                    PlayerBtn { icon: player.now && player.now.paused ? "play" : "pause"; tip: "Play or pause"; iconSize: 26; onClicked: app.ask("pause", {}) }
                    PlayerBtn { icon: "back10"; tip: "Back 10 seconds"; onClicked: player.seekBy(-10000) }
                    PlayerBtn { icon: "on10"; tip: "Forward 10 seconds"; onClicked: player.seekBy(10000) }
                    PlayerBtn { visible: !!player.now && !!player.now.next; icon: "next"; tip: "Next episode"; onClicked: app.ask("next", {}) }
                    PlayerBtn { icon: player.muted || player.volume === 0 ? "muted" : "volume"; tip: "Mute"; onClicked: player.toggleMute() }
                    Item {
                        width: 116
                        height: 52
                        Rectangle { anchors.verticalCenter: parent.verticalCenter; width: 100; height: 5; radius: 2.5; color: Qt.rgba(1, 1, 1, 0.25); Rectangle { height: 5; radius: 2.5; width: player.muted ? 0 : player.volume } }
                        MouseArea { id: volumeArea; anchors.fill: parent; cursorShape: Qt.PointingHandCursor; onPressed: mouse => player.setVolume(mouse.x); onPositionChanged: mouse => player.setVolume(mouse.x); onReleased: { player.setVolume(player.volume, true); player.forceActiveFocus() } }
                    }
                    T { height: 52; leftPadding: 8; verticalAlignment: Text.AlignVCenter; text: Words.clock(seek.shown) + " of " + Words.clock(seek.length) }
                    T { height: 52; leftPadding: 10; verticalAlignment: Text.AlignVCenter; color: Theme.quiet; visible: player.width > 1000; text: "Ends at " + Words.timeOfDay(player.clockNow + Math.max(0, seek.length - seek.shown)) }
                }
                Row {
                    anchors { right: parent.right; rightMargin: -12 }
                    spacing: 4
                    PlayerBtn { id: audioButton; visible: !!player.now && player.now.audio.length > 1; icon: "audio"; tip: "Audio"; on: audioMenu.visible; onClicked: audioMenu.visible ? audioMenu.close() : audioMenu.open()
                        Choices { id: audioMenu; y: -height - 10; x: parent.width - width; options: player.now ? player.now.audio.map(track => ({ value: track.index, text: track.label })) : []; value: player.now ? player.now.audioIndex : null; onChosen: index => { close(); app.ask("pick-track", { kind: "audio", index }) } onClosed: player.forceActiveFocus() } }
                    PlayerBtn { visible: !!player.now && player.now.subtitles.length > 0; icon: "subtitles"; tip: "Subtitles"; on: subtitleMenu.visible; onClicked: subtitleMenu.visible ? subtitleMenu.close() : subtitleMenu.open()
                        Choices { id: subtitleMenu; y: -height - 10; x: parent.width - width; options: [{ value: -1, text: "No subtitles" }].concat(player.now ? player.now.subtitles.map(track => ({ value: track.index, text: track.label })) : []); value: player.now ? player.now.subtitlesIndex : -1; onChosen: index => { close(); app.ask("pick-track", { kind: "subtitles", index }) } onClosed: player.forceActiveFocus() } }
                    PlayerBtn { visible: player.episode; icon: "list"; tip: "Episodes"; on: player.drawer; onClicked: { player.drawer = !player.drawer; if (player.drawer) episodes.load() } }
                    PlayerBtn { icon: "info"; tip: "Playback details"; on: player.numbers; onClicked: player.numbers = !player.numbers }
                    PlayerBtn { icon: app.isFullscreen ? "window" : "full"; tip: "Fullscreen"; onClicked: app.toggleFullscreen() }
                }
            }
        }
    }
    property real clockNow: Date.now()
    Timer { interval: 5000; running: player.showing; repeat: true; triggeredOnStart: true; onTriggered: player.clockNow = Date.now() }

    // Skip intro, or the next episode during the credits. Stays when the other controls fade.
    Btn {
        id: skip
        property bool fresh: false
        readonly property string label: player.now ? player.now.button : ""
        onLabelChanged: { fresh = label !== ""; if (fresh) { text = label; fade.restart() } }
        Timer { id: fade; interval: 10000; onTriggered: skip.fresh = false }
        kind: "solid"
        big: true
        iconAfter: "right"
        anchors { right: parent.right; rightMargin: Theme.edge; bottom: parent.bottom; bottomMargin: 140 }
        opacity: label !== "" && !player.leaving && !player.drawer && (fresh || player.showing) ? 1 : 0
        visible: opacity > 0
        Behavior on opacity { NumberAnimation { duration: 220 } }
        onClicked: { app.ask("skip", {}); player.forceActiveFocus() }
    }

    Numbers { visible: player.numbers && !player.leaving; anchors { left: parent.left; leftMargin: Theme.edge; top: parent.top; topMargin: 96 } }

    Rectangle {
        id: episodes
        property var list: []
        property string show
        function load() {
            const id = player.item.showId
            if (show !== id) list = []
            show = id
            app.ask("episodes", { show: id }, answer => { if (!answer.ok) return app.fail(answer); episodes.list = answer.value; view.positionViewAtIndex(Math.max(0, answer.value.findIndex(each => each.id === player.item.id)), ListView.Center) })
        }
        width: Math.min(460, 0.5 * parent.width)
        height: parent.height
        // How far out it is, instead of where, so a growing window doesn’t drag it across the screen.
        property real out: player.drawer ? 1 : 0
        x: parent.width - width * out
        visible: out > 0
        color: "#e8101418"
        Behavior on out { NumberAnimation { duration: 260; easing.type: Easing.OutCubic } }
        MouseArea { anchors.fill: parent; hoverEnabled: true }
        T { x: 24; y: 26; text: "Episodes"; font.pixelSize: 1.3 * Theme.base; font.weight: Font.DemiBold }
        Btn { anchors { right: parent.right; rightMargin: 14; top: parent.top; topMargin: 18 } kind: "bare"; round: true; icon: "close"; tip: "Close"; onClicked: player.drawer = false }
        ListView {
            id: view
            anchors { fill: parent; topMargin: 80; leftMargin: 12; rightMargin: 12 }
            clip: true
            model: episodes.list
            spacing: 2
            boundsBehavior: Flickable.StopAtBounds
            Glide { view: view }
            delegate: Rectangle {
                required property var modelData
                readonly property bool current: !!player.item && modelData.id === player.item.id
                width: ListView.view.width
                height: 92
                radius: 12
                color: current ? Qt.rgba(1, 1, 1, 0.18) : rowArea.containsMouse ? Qt.rgba(1, 1, 1, 0.1) : "transparent"
                Rectangle { x: 10; y: 10; width: 128; height: 72; radius: 8; color: Qt.rgba(1, 1, 1, 0.08) }
                Art { x: 10; y: 10; width: 128; height: 72; radius: 8; aim: 0.5; source: Words.wide(modelData) || "" }
                Column {
                    anchors { left: parent.left; leftMargin: 152; right: parent.right; rightMargin: 12; verticalCenter: parent.verticalCenter }
                    spacing: 2
                    T { width: parent.width; text: modelData.name; wrapMode: Text.WordWrap; maximumLineCount: 2; font.weight: Font.Medium }
                    T { color: Theme.quiet; font.pixelSize: 0.92 * Theme.base; text: Words.join([Words.place(modelData), current ? "Playing" : modelData.resumeMs > 0 ? Words.minutes(modelData.runtimeMs - modelData.resumeMs) + " left" : modelData.watched ? "Watched" : modelData.runtimeMs > 0 && Words.minutes(modelData.runtimeMs)]) }
                }
                MouseArea { id: rowArea; anchors.fill: parent; hoverEnabled: true; cursorShape: Qt.PointingHandCursor; onClicked: { player.drawer = false; if (!current) app.play(modelData) } }
            }
        }
    }
}
